// Aurora over a starfield with a landscape along the horizon.
//
// Pass 1 (fs_columns) computes everything about the sky that depends only on
// the column (curtain folds, lower edges and patches; the realistic mode keeps
// where its islands can be seen) once per offscreen column, into a small float
// texture, along with how high the land reaches there (row 2); the same pass
// works out the land's heights once per column of the target itself (rows 4
// and 5, see fs_columns). Pass 2 (fs_aurora) draws the sky into a
// reduced-resolution offscreen texture, reading the sky's columns and storing
// gamma-encoded colour. Pass 3 upscales that to the target with linear filtering (fs_blit / fs_blit_srgb,
// over the sky's part of the picture) and draws the land over it at the
// target's own resolution (fs_land_blit / fs_land_blit_srgb, over a band along
// the horizon), so the foreground stays crisp however small the sky is
// rendered. They are separate draws so the big upscale stays a plain texture
// read.
//
// Everything is a pure function of the uniforms and the pixel position:
// integer hashes, no random textures, so output is deterministic.

// One of the realistic mode's islands, packed (see `Island`, and
// src/render/islands.rs, which works them out once per frame).
struct IslandData {
    place: vec4<f32>,   // b.xy, rot.xy
    shape: vec4<f32>,   // k, m, len, wid
    look: vec4<f32>,    // lum, amp, phase, rays
    more: vec4<f32>,    // drift, lilt.xy, unused
};

// A firework burst (see src/fireworks.rs); all zeroes when there is none.
struct BurstData {
    place: vec4<f32>, // centre (x as a fraction of the width, y), radius, age
    tint: vec4<f32>,  // colour, then a number that varies its sparks
};

struct Uniforms {
    pal0: vec4<f32>,      // lower fringe colour
    pal1: vec4<f32>,      // main curtain colour
    pal2: vec4<f32>,      // upper fringe colour
    res: vec2<f32>,       // offscreen size in pixels
    camera: vec2<f32>,    // pan offset in screen heights
    time: f32,
    brightness: f32,
    intensity: f32,
    star_density: f32,
    seed: u32,
    horizon: u32,         // 0 hills, 1 mountains, 2 snowfield, 3 forest, 4 lake
    realism: u32,        // 0 efficient, 1 realistic (spike)
    dance: u32,          // realistic only: 0 calm, 1 rolling, 2 substorm
    pan: f32,            // travel along the landscape (see land_x)
    detail: u32,         // realistic only: 0 light, 1 standard, 2 rich
    tree_shape: u32,     // realistic only: 0 simple, 1 natural
    tree_light: u32,     // realistic only: 0 off, 1 soft, 2 rich
    near_from: f32,      // the near land's stretch of ground (see land_x)
    near_to: f32,        // the stretch it is fading to
    near_fade: f32,      // 0 holding on near_from .. 1 arrived at near_to
    window: f32,         // the cabin and its window: 0 none .. 1
    lights: f32,         // the share of the fairy lights that are lit
    meteor_glow: f32,    // the shooting star's brightness; 0 when there is none
    meteor_travel: f32,  // how far its head has gone, in screen heights
    meteor_tail: f32,    // the length of its trail
    snow: f32,           // how much snow lies on the ground, 0..1
    snowfall: f32,       // how heavily it is snowing, 0..1
    target_px: f32,      // one target pixel in screen heights
    loop_clock: f32,     // where the flakes' and fireflies' loop is, 0..1
    fireflies: f32,      // how many of the fireflies are out, 0..1
    halloween: f32,      // how far into Halloween it is, 0..1
    village: f32,        // the village's second cabin: 0 none .. 1 (see lodge_x)
    bethlehem: f32,      // the Star of Bethlehem: 0 none .. 1
    meteor_place: vec4<f32>, // start (x as a fraction of the width, y), heading
    moon_place: vec4<f32>,   // x (a fraction of the width), y, radius, phase; radius 0 for none
    flock_place: vec4<f32>,  // the geese's height, heading, progress across the sky, wingspan
    flock_more: vec4<f32>,   // how many geese (0 for none), where their wings are in the beat
    visitor_place: vec4<f32>, // 0 none, 1 fox, 2 deer; x (a fraction of the width), heading, height
    visitor_more: vec4<f32>,  // where its legs are in their stride
    loon_place: vec4<f32>,    // x (a fraction of the width), waterline, heading, length; length 0 for none
    loon_more: vec4<f32>,     // how far under it is, a ring's x and age (over 1 for none)
    planet_a: vec4<f32>,      // x (a fraction of the width), y, brightness, kind (1 to 4; 0 for none)
    planet_b: vec4<f32>,      // the same for the second planet
    planet_c: vec4<f32>,      // the satellite: x, y, glow, kind 5 (0 for none)
    milky_a: vec4<f32>,       // the Milky Way: direction x and y, offset, strength (0 for none)
    milky_b: vec4<f32>,       // where along it is brightest, then zeros
    festival: vec4<f32>,      // the lights' palette, the window's motif, how many candles are lit, 0
    moon_look: vec4<f32>,     // the moon's tint (r, g, b), and the strength of a halo ring round it
    ufo: vec4<f32>,           // a flying saucer: place (x, y), how much it shows, 0
    drift_a: vec4<f32>,       // what drifts by: shape (1 to 8; 0 for none), amount, rising, 0
    drift_b: vec4<f32>,       // its colour, then 1 for a mix of festive colours
    bursts: array<BurstData, 3>,
    islands: array<IslandData, 5>, // realistic only (see load_island)
};

@group(0) @binding(0) var<uniform> u: Uniforms;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>, // (0,0) top-left, (1,1) bottom-right
};

// One triangle that covers the whole viewport.
@vertex
fn vs_fullscreen(@builtin(vertex_index) i: u32) -> VsOut {
    let x = f32(i32(i & 1u) * 4 - 1);
    let y = f32(i32(i >> 1u) * 4 - 1);
    var out: VsOut;
    out.pos = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>((x + 1.0) * 0.5, (1.0 - y) * 0.5);
    return out;
}

// ---- hashing and noise -------------------------------------------------

// Hash of an integer lattice point (plus a salt), in [0, 1).
// One multiply-xorshift round: noise is evaluated ~90 times per pixel, so
// this is the hottest code in the shader.
fn hash2(p: vec2<i32>, salt: u32) -> f32 {
    var h = bitcast<u32>(p.x) * 0x27d4eb2du ^ bitcast<u32>(p.y) * 0x165667b1u;
    h += salt * 0x9E3779B9u + u.seed * 0x85EBCA6Bu;
    h ^= h >> 15u;
    h *= 0x2c1b3c6du;
    h ^= h >> 13u;
    return f32(h >> 8u) / 16777216.0;
}

fn vnoise(p: vec2<f32>, salt: u32) -> f32 {
    let fl = floor(p);
    let i = vec2<i32>(fl);
    let f = p - fl;
    let w = f * f * (3.0 - 2.0 * f);
    let a = hash2(i, salt);
    let b = hash2(i + vec2<i32>(1, 0), salt);
    let c = hash2(i + vec2<i32>(0, 1), salt);
    let d = hash2(i + vec2<i32>(1, 1), salt);
    return mix(mix(a, b, w.x), mix(c, d, w.x), w.y);
}

// Fractal value noise; `octaves` is at most 4 everywhere in this file.
fn fbm(p: vec2<f32>, octaves: i32, salt: u32) -> f32 {
    var sum = 0.0;
    var amp = 0.5;
    var norm = 0.0;
    var q = p;
    for (var o = 0; o < octaves; o++) {
        sum += amp * vnoise(q, salt + u32(o) * 101u);
        norm += amp;
        amp *= 0.5;
        q = q * 2.03 + vec2<f32>(17.1, 9.7);
    }
    return sum / norm;
}

// ---- scene pieces ------------------------------------------------------

// The per-column part of one aurora curtain at horizontal position `x`
// (screen heights): (folded x, lower edge height, patch strength).
fn curtain_column(x: f32, base: f32, salt: u32) -> vec3<f32> {
    let t = u.time;
    let wav = 0.35 + 0.65 * u.intensity;

    // Fold the curtain sideways so rays bunch and spread along it.
    let fold = vnoise(vec2<f32>(x * 0.6, t * 0.03), salt) - 0.5;
    let xw = x + fold * 0.9 * wav;

    // Lower edge: a slow, large wave across the sky.
    let edge = base + (fbm(vec2<f32>(xw * 1.6, t * 0.05), 2, salt + 7u) - 0.5) * 0.55 * wav;

    // Curtains come in separate ribbons with dark gaps between them.
    let pn = vnoise(vec2<f32>(xw * 0.9 - t * 0.02, 3.0), salt + 29u);
    let patches = 0.03 + 0.97 * smoothstep(0.2, 0.85, pn) * smoothstep(0.2, 0.85, pn);
    return vec3<f32>(xw, edge, patches);
}

// One aurora curtain at height `y` (screen heights, up from the bottom), in
// the column described by `column` (from `curtain_column`). Returns colour
// (linear, unclamped).
fn curtain(y: f32, column: vec3<f32>, height: f32, gain: f32, ray_octaves: i32, salt: u32) -> vec3<f32> {
    let t = u.time;
    let xw = column.x;
    let d = y - column.y;
    let patches = column.z;
    // Below the lower edge the curtain is exactly zero (`lower` is 0), so
    // skip the costly rays there.
    if (d <= -0.02) {
        return vec3<f32>(0.0);
    }

    // Sharp lower edge, soft fade upward.
    let lower = smoothstep(-0.02, 0.01, d);
    let upper = exp(-max(d, 0.0) / height);
    let profile = lower * upper;

    // Vertical rays: noise stretched tall, drifting slowly sideways.
    let r = fbm(vec2<f32>(xw * 26.0 + t * 0.12, d * 0.7 - t * 0.04), ray_octaves, salt + 13u);
    let rays = 0.15 + 2.6 * r * r * r;

    let a = profile * rays * patches * gain;

    // Colour by height above the lower edge: thin fringe, body, upper fringe.
    // The lower fringe shows only where rays are bright, so it does not
    // read as a drawn outline along dim stretches of the curtain.
    let fringe = (1.0 - smoothstep(-0.01, 0.012, d)) * clamp(rays * patches * 1.4, 0.0, 1.0);
    var col = mix(u.pal1.rgb, u.pal0.rgb, fringe);
    col = mix(col, u.pal2.rgb, smoothstep(height * 0.5, height * 1.6, d));
    return col * a;
}

fn stars(p: vec2<f32>) -> f32 {
    let scale = 90.0;
    let q = p * scale;
    let cell = vec2<i32>(floor(q));
    let h = hash2(cell, 5003u);
    if (h > u.star_density * 0.22) {
        return 0.0;
    }
    let jitter = vec2<f32>(hash2(cell, 5011u), hash2(cell, 5021u)) * 0.7 + 0.15;
    let offs = (fract(q) - jitter) * u.res.y / scale; // in pixels
    let size = 0.36 + 0.12 * hash2(cell, 5039u);
    let mag = pow(hash2(cell, 5051u), 4.0);
    let tw = 0.75 + 0.25 * sin(u.time * (1.0 + 2.5 * h) + h * 40.0);
    return exp(-dot(offs, offs) / (size * size)) * (0.04 + 0.6 * mag) * tw;
}

// The shooting star in flight: a bright head, its trail fading behind it.
// (Realistic only; `p` is the screen position, so it ignores the camera, and
// `px` one target pixel in screen heights.)
fn meteor_light(p: vec2<f32>, px: f32) -> vec3<f32> {
    let start = vec2<f32>(u.meteor_place.x * u.res.x / u.res.y, u.meteor_place.y);
    let dir = u.meteor_place.zw;
    let head = start + dir * u.meteor_travel;
    let back = clamp(dot(head - p, dir), 0.0, u.meteor_tail);
    let off = length(p - (head - dir * back));
    let width = max(0.0011, 0.9 * px);
    let fade = 1.0 - back / max(u.meteor_tail, 0.0001);
    let shine = u.meteor_glow * fade * fade * exp(-off * off / (width * width));
    return vec3<f32>(0.85, 0.92, 1.0) * (1.2 * shine);
}

// ---- land ----------------------------------------------------------------
//
// The land is up to three overlapping ridges, each a height per column
// (screen heights): layer 0 the farthest and palest, 2 the nearest and
// darkest. Both render modes draw the same land. `u.horizon` picks the
// landscape: 0 hills and trees, 1 mountain ridges, 2 snowfield, 3 forest
// edge, 4 lake shore.

// Conifers standing on `ground`: spires, each with its own height, width,
// lean and drooping tiers. Most cells of width `w` are empty: `lone` is the
// chance of a tree out in the open, and now and then a few gather in a stand.
// `slim` scales every tree's width. No tree stands within `clear.y` of
// `clear.x` (the cabin's clearing; `vec2(0.0)` clears nothing).
fn tree_line(x: f32, w: f32, ground: f32, hmin: f32, hrange: f32, lone: f32, slim: f32, salt: u32, clear: vec2<f32>) -> f32 {
    let col = floor(x / w);
    var top = ground;
    // Only the Realistic look, and only if asked, draws natural trees.
    let natural = u.realism == 1u && u.tree_shape == 1u;
    for (var k = -2; k <= 2; k++) {
        let c = col + f32(k);
        let ci = vec2<i32>(i32(c), 79);
        let stand = smoothstep(0.58, 0.72, vnoise(vec2<f32>(c * 0.09, 2.5), salt + 6u));
        if (hash2(ci, salt) > mix(lone, max(lone, 0.75), stand)) {
            continue;
        }
        let hr = hash2(ci, salt + 1u);
        let th = hmin + hrange * hr * hr;
        let cx = (c + 0.5 + 0.9 * (hash2(ci, salt + 2u) - 0.5)) * w;
        if (abs(cx - clear.x) < clear.y) {
            continue;
        }
        let lean = 0.7 + 0.6 * hash2(ci, salt + 5u);
        // Natural trees come in kinds: narrow spruce, fir, broad, and now and
        // then a thin bare snag.
        let kind = hash2(ci, salt + 8u);
        let kind_width = select(select(1.4, 1.1, kind < 0.8), 0.8, kind < 0.3);
        let snag = kind > 0.94;
        let wk = select(1.0, kind_width * select(1.0, 0.45, snag), natural);
        let hw = th * (0.17 + 0.17 * hash2(ci, salt + 3u)) * select(lean, 2.0 - lean, x > cx) * slim * wk;
        let dx = abs(x - cx) / hw;
        var shape: f32;
        if (natural) {
            shape = natural_tree(dx, ci, salt, kind, snag, x > cx);
        } else {
            // Branch tiers: deep at the skirt, vanishing toward the tip.
            let tiers = 1.0 - 0.3 * dx * fract((1.0 - dx) * (4.0 + 4.0 * hash2(ci, salt + 4u)));
            shape = max(1.0 - dx * tiers, 0.0);
        }
        let tree = ground + th * shape;
        top = max(top, select(top, tree, dx < 1.0));
    }
    // Ragged outlines, on the trees only.
    let rough = vnoise(vec2<f32>(x * 260.0, 0.5), salt + 7u) - 0.5;
    return top + rough * select(0.006, 0.008, natural) * smoothstep(0.0, 0.008, top - ground);
}

// A natural conifer's height (0..1 of the tree's own) at `dx`, its distance
// from the trunk in half widths (0 trunk, 1 skirt). Its body tapers by kind
// (narrow spruce are the most slender, broad firs the fullest), and the boughs
// are a sawtooth in height: each tier rises up and in from a drooping tip, so
// the outline steps down at every tier's end, the tiers evenly spaced up the
// tree but each with its own droop. A snag has few, deep tiers.
fn natural_tree(dx: f32, ci: vec2<i32>, salt: u32, kind: f32, snag: bool, right: bool) -> f32 {
    let tiers = select(4.0 + floor(3.0 * hash2(ci, salt + 4u)), 3.0, snag);
    let taper = select(select(0.95, 1.05, kind < 0.8), 1.25, kind < 0.3);
    let v = pow(max(1.0 - dx, 0.0), taper);
    // Each side has its own tier phase and droops, so no tree is symmetric.
    let side = select(0, 1, right);
    let s = v * tiers + 0.4 * hash2(vec2<i32>(ci.x, ci.y + side), salt + 10u);
    let i = floor(s);
    let droop = select(0.9, 1.2, snag) * (0.35 + 1.1 * hash2(vec2<i32>(ci.x * 16 + i32(i), ci.y + side), salt + 9u)) / tiers;
    return max(v - droop * (1.0 - (s - i)), 0.0);
}

// The lake's surface (screen heights): everything below it that the near
// bank does not cover is water.
const WATER: f32 = 0.17;

// Which side the forest and the lake's near bank stand on: -1 left, 1 right.
fn land_side() -> f32 {
    return select(-1.0, 1.0, hash2(vec2<i32>(5, 91), 7700u) < 0.5);
}

// How far to that side the ground at x is: about x itself across the screen
// when nothing has moved, and swinging back the other way further along
// (every 1.8 screen heights, a 16:9 screen's width), so that however far
// the view has panned it holds both a stand and a clearing.
fn sideways(x: f32) -> f32 {
    return land_side() * sin(1.75 * x);
}

// How much the lake's near bank rises at x.
fn lake_rise(x: f32) -> f32 {
    return smoothstep(0.3, 1.2, sideways(x) + 0.4 * fbm(vec2<f32>(x * 1.1, 2.5), 2, 7531u));
}

// The near layer's ground at x, without its trees.
fn near_ground(x: f32) -> f32 {
    if (u.horizon == 4u) {
        return 0.008 + 0.014 * fbm(vec2<f32>(x * 2.7, 1.5), 2, 7533u) + 0.075 * lake_rise(x);
    }
    if (u.horizon == 3u) {
        return 0.015 + 0.035 * fbm(vec2<f32>(x * 1.9, 1.5), 2, 7631u);
    }
    if (u.horizon == 2u) {
        return 0.035 + 0.006 * sin(x * 1.3 + 0.7) + 0.035 * fbm(vec2<f32>(x * 1.3, 3.5), 2, 7431u);
    }
    if (u.horizon == 1u) {
        return 0.025 + 0.04 * fbm(vec2<f32>(x * 0.8, 1.5), 2, 7003u);
    }
    let n = fbm(vec2<f32>(x * 2.3 + 2.0, 1.5), 2, 7003u);
    return 0.02 + 0.14 * n * n;
}

// Height of land layer `layer` (0 far, 1 middle, 2 near) at horizontal
// position x; 0 where the horizon style has no such layer. `clear` is the
// near layer's clearing (see tree_line).
// SAFETY NET: horizon_top() (below) must stay above the highest value this
// can return, or the top of the land is cut off. With hash2, vnoise and fbm
// all in [0, 1), and tree_line adding at most hmin + hrange + 0.003, the
// maxima are:
//   hills:     far 0.26, middle 0.20 + trees 0.035 = 0.235,
//              near 0.16 + trees 0.108 = 0.268;
//   mountains: far 0.07 + 0.19 = 0.26, middle 0.06 + 0.22 = 0.28,
//              near 0.065 + trees 0.031 = 0.096;
//   snowfield: far 0.20, middle 0.092 + trees 0.043 = 0.135, near 0.076;
//   forest:    far 0.17, middle 0.11 + trees 0.033 = 0.143,
//              near 0.05 + trees 0.283 = 0.333 (needs FOREST_TOP);
//   lake:      far 0.27, middle 0.194 + trees 0.025 = 0.219,
//              near 0.097 + trees 0.103 = 0.20.
// The cabin yard (see near_land) adds at most 0.085 to the near ground, so at
// most 0.245, on the hills.
// Raise HORIZON_TOP or FOREST_TOP if you raise any of these.
fn land_height(x: f32, layer: i32, clear: vec2<f32>) -> f32 {
    if (u.horizon == 4u) {
        // Lake shore: hills beyond the far shore, the far shore's low
        // wooded bank, and the near bank rising to one side.
        if (layer == 0) {
            return 0.2 + 0.07 * fbm(vec2<f32>(x * 0.9 + 3.0, 9.5), 2, 7501u);
        }
        if (layer == 1) {
            let bank = 0.176 + 0.018 * fbm(vec2<f32>(x * 1.3 + 5.0, 4.5), 2, 7511u);
            return tree_line(x + 7.0, 0.006, bank, 0.006, 0.016, 0.7, 1.0, 7521u, vec2<f32>(0.0));
        }
        return tree_line(x, 0.02, near_ground(x), 0.03, 0.07, 0.02 + 0.33 * lake_rise(x), 1.0, 7541u, clear);
    }
    if (u.horizon == 3u) {
        // Forest edge: low hills, a distant unbroken treeline, and tall
        // conifers crowding in from one side.
        if (layer == 0) {
            return 0.08 + 0.09 * fbm(vec2<f32>(x * 1.0 + 13.0, 9.5), 2, 7601u);
        }
        if (layer == 1) {
            let ridge = 0.055 + 0.055 * fbm(vec2<f32>(x * 1.4 + 9.0, 4.5), 2, 7611u);
            return tree_line(x + 5.0, 0.007, ridge, 0.01, 0.02, 0.8, 1.0, 7621u, vec2<f32>(0.0));
        }
        let dense = smoothstep(-0.15, 0.75, sideways(x) + 0.6 * (vnoise(vec2<f32>(x * 1.3, 8.5), 7633u) - 0.5));
        return tree_line(x, 0.04, near_ground(x), 0.04 + 0.1 * dense, 0.05 + 0.09 * dense, mix(0.07, 0.92, dense), 0.55, 7641u, clear);
    }
    if (u.horizon == 2u) {
        // Snowfield: pale fells, a dark band of scattered trees at the far
        // edge of the plain, and the open snow in front.
        if (layer == 0) {
            return 0.07 + 0.13 * fbm(vec2<f32>(x * 1.1 + 21.0, 9.5), 2, 7411u);
        }
        if (layer == 1) {
            let edge = 0.07 + 0.006 * sin(x * 2.1) + 0.004 * sin(x * 5.3 + 1.0)
                + 0.012 * fbm(vec2<f32>(x * 1.5, 6.5), 2, 7401u);
            return tree_line(x + 3.0, 0.011, edge, 0.012, 0.028, 0.3, 1.0, 7421u, vec2<f32>(0.0));
        }
        return near_ground(x);
    }
    if (u.horizon == 1u) {
        // Mountains: two ranges of peaks, the far one in haze, and low
        // foothills with a few trees.
        if (layer == 0) {
            let n = fbm(vec2<f32>(x * 0.75 + 7.7, 9.5), 3, 7101u);
            let ridge = 1.0 - abs(n * 2.0 - 1.0);
            return 0.07 + 0.19 * ridge * sqrt(ridge);
        }
        if (layer == 1) {
            let n = fbm(vec2<f32>(x * 1.3, 0.5), 4, 7001u);
            let ridge = 1.0 - abs(n * 2.0 - 1.0);
            return 0.06 + 0.22 * ridge * ridge;
        }
        return tree_line(x, 0.012, near_ground(x), 0.01, 0.018, 0.06, 1.0, 7013u, clear);
    }
    // Hills: three rolling ridges with a scattering of conifers, small on
    // the middle ridge and larger on the near one.
    if (layer == 0) {
        return 0.12 + 0.14 * fbm(vec2<f32>(x * 1.2 + 31.0, 9.5), 2, 7101u);
    }
    if (layer == 1) {
        let ridge = 0.07 + 0.13 * fbm(vec2<f32>(x * 1.7 + 17.0, 4.5), 2, 7311u);
        return tree_line(x + 11.0, 0.009, ridge, 0.01, 0.022, 0.1, 1.0, 7301u, vec2<f32>(0.0));
    }
    return tree_line(x, 0.018, near_ground(x), 0.03, 0.075, 0.12, 1.0, 7203u, clear);
}

// ---- the cabin yard ------------------------------------------------------
//
// From early December to the end of winter a cabin stands on the near ground
// with two small conifers beside it, in a clearing. It is part of the near
// layer's outline (see near_land), so it is lit, smoothed and cross-faded as
// the land is; its window and the lights are painted over it (see decorate).
// Lengths are screen heights, x from the cabin's middle, y up from its foot.

const CABIN_HW: f32 = 0.03;   // half the cabin's width
const EAVES: f32 = 0.022;
const RIDGE: f32 = 0.044;
const TREE_A: vec3<f32> = vec3<f32>(-0.062, 0.085, 0.022); // x, height, half-width
const TREE_B: vec3<f32> = vec3<f32>(0.058, 0.062, 0.017);
const YARD_HW: f32 = 0.1;     // nothing of the yard is further out than this
const CLEARING: f32 = 0.105;  // no other near tree stands this close

fn roof_height(x: f32) -> f32 {
    return EAVES + (RIDGE - EAVES) * (1.0 - abs(x) / CABIN_HW);
}

// One of the yard's conifers, in four stepped tiers; -1 beside it.
fn yard_tree(x: f32, t: vec3<f32>) -> f32 {
    let v = 1.0 - abs(x - t.x) / t.z;
    if (v <= 0.0) {
        return -1.0;
    }
    return t.y * max(v - 0.16 * (1.0 - fract(v * 4.0)), 0.0);
}

// How high the yard stands at x; -1 where there is nothing.
fn yard_height(x: f32) -> f32 {
    var h = max(yard_tree(x, TREE_A), yard_tree(x, TREE_B));
    if (abs(x) < CABIN_HW) {
        h = max(h, roof_height(x));
    }
    if (x > 0.012 && x < 0.019) {
        h = max(h, 0.047); // the chimney
    }
    return h;
}

// Where on the screen the cabin stands while the near land is on the stretch
// at `offset`: each stretch has its own spot (on the lake, on the bank's
// side), far enough in that the whole yard shows.
fn cabin_x(offset: f32) -> f32 {
    let aspect = u.res.x / u.res.y;
    let h = hash2(vec2<i32>(i32(round(offset * 97.0)), 131), 8801u);
    var x = (h - 0.5) * 0.7 * aspect;
    if (u.horizon == 4u) {
        x = land_side() * (0.2 + 0.2 * h) * aspect;
    }
    let reach = max(0.5 * aspect - CLEARING, 0.0);
    return clamp(x, -reach, reach);
}

// ---- the village's lodge -------------------------------------------------
//
// From 20 December (u.village > 0) a second, bigger cabin stands beside the
// first, with a conifer on each side, to make a small Christmas village. It
// is built like the first: part of the near layer's outline, its windows and
// lights painted over it (see decorate_lodge).

const LODGE_HW: f32 = 0.038;
const LODGE_EAVES: f32 = 0.027;
const LODGE_RIDGE: f32 = 0.056;
const LODGE_TREE_A: vec3<f32> = vec3<f32>(0.075, 0.072, 0.021);  // x, height, half-width
const LODGE_TREE_B: vec3<f32> = vec3<f32>(-0.07, 0.05, 0.016);
const LODGE_WINDOW_A: vec2<f32> = vec2<f32>(0.016, 0.015);
const LODGE_WINDOW_B: vec2<f32> = vec2<f32>(-0.017, 0.015);
const LODGE_GAP: f32 = 0.2;   // between the two cabins' middles

fn lodge_roof(x: f32) -> f32 {
    return LODGE_EAVES + (LODGE_RIDGE - LODGE_EAVES) * (1.0 - abs(x) / LODGE_HW);
}

// How high the lodge's yard stands at x; -1 where there is nothing.
fn lodge_height(x: f32) -> f32 {
    var h = max(yard_tree(x, LODGE_TREE_A), yard_tree(x, LODGE_TREE_B));
    if (abs(x) < LODGE_HW) {
        h = max(h, lodge_roof(x));
    }
    if (x > -0.025 && x < -0.017) {
        h = max(h, 0.058); // the chimney
    }
    return h;
}

// Where the lodge stands when the first cabin stands at `home`: out towards
// the screen's edge (the bank, on the lake), or the other side if that would
// put it off the screen. Closer on a narrow screen.
fn lodge_x(home: f32) -> f32 {
    let aspect = u.res.x / u.res.y;
    let gap = clamp(0.3 * aspect, 0.12, LODGE_GAP);
    let reach = max(0.5 * aspect - CLEARING, 0.0);
    let away = select(-1.0, 1.0, home >= 0.0);
    let x = home + away * gap;
    return select(home - away * gap, x, abs(x) <= reach);
}

// The near layer's height at screen x on the stretch at `offset`, with the
// cabin yard in it when there is one, and the lodge's beside it.
fn near_land(x: f32, offset: f32) -> f32 {
    var home = 0.0;
    var lodge = 0.0;
    var clear = vec2<f32>(0.0);
    if (u.window > 0.0) {
        home = cabin_x(offset);
        clear = vec2<f32>(home + offset, CLEARING);
        if (u.village > 0.0) {
            lodge = lodge_x(home);
            // One clearing for both yards.
            clear = vec2<f32>(0.5 * (home + lodge) + offset, 0.5 * abs(lodge - home) + CLEARING);
        }
    }
    // (One call for both cases: each copy of the land is slow to compile.)
    var h = land_height(x + offset, 2, clear);
    if (u.window > 0.0) {
        h = max(h, near_ground(home + offset) + yard_height(x - home));
        if (u.village > 0.0) {
            h = max(h, near_ground(lodge + offset) + lodge_height(x - lodge));
        }
    }
    return h;
}

// A colour as the eye sees it (encoded), in the target's own encoding.
fn to_target(c: vec3<f32>, srgb: bool) -> vec3<f32> {
    return select(c, pow(max(c, vec3<f32>(0.0)), vec3<f32>(2.2)), srgb);
}

const WINDOW_AT: vec2<f32> = vec2<f32>(-0.011, 0.012);
const WINDOW_HW: f32 = 0.0065;

// A warm window at `at`, shining at strength `power`, and its glow, over the
// encoded colour `c` at `q`.
fn window_over(c_in: vec3<f32>, q: vec2<f32>, at: vec2<f32>, power_in: f32, px: f32) -> vec3<f32> {
    // Firelight: the window shimmers a few percent, each in its own time.
    let flick = 1.0 + 0.045 * sin(u.time * 7.3 + at.x * 611.0) + 0.035 * sin(u.time * 12.1 + at.x * 233.0 + 1.7)
        + 0.02 * sin(u.time * 3.1 + at.y * 97.0);
    let power = power_in * flick;
    let away = q - at;
    var c = c_in + vec3<f32>(0.2, 0.11, 0.03) * (power * exp(-dot(away, away) / (0.016 * 0.016)));
    let edge = max(abs(away.x), abs(away.y)) - WINDOW_HW;
    let pane = 1.0 - smoothstep(-0.5 * px, 0.5 * px, edge);
    // The glazing bars.
    let bar = 1.0 - smoothstep(0.0004, 0.0004 + px, min(abs(away.x), abs(away.y)));
    let light = vec3<f32>(1.0, 0.74, 0.38) * ((0.35 + 0.65 * power) * (1.0 - 0.4 * bar));
    c = mix(c, light, pane);
    return c;
}

// The bulb colour `hue` (0..1) picks in the festival's palette (u.festival.x:
// 1 pink, 2 green, 3 red-white-blue, 4 red-white, 5 pastel, 6 orange and
// purple, 7 gold, 8 red and gold, 9 blue and white, 10 rainbow, 11 purple,
// green and gold).
fn festival_bulb(hue: f32) -> vec3<f32> {
    let k = min(u32(hue * 6.0), 5u);
    let palette = u32(u.festival.x + 0.5);
    var t = array<vec3<f32>, 6>(
        vec3<f32>(1.0, 0.35, 0.6), vec3<f32>(1.0, 0.7, 0.82), vec3<f32>(1.0, 0.2, 0.35),
        vec3<f32>(1.0, 0.5, 0.7), vec3<f32>(1.0, 0.9, 0.95), vec3<f32>(0.9, 0.3, 0.55));
    switch (palette) {
        case 2u: {
            t = array<vec3<f32>, 6>(
                vec3<f32>(0.2, 0.95, 0.4), vec3<f32>(0.5, 1.0, 0.4), vec3<f32>(1.0, 0.85, 0.3),
                vec3<f32>(0.9, 1.0, 0.9), vec3<f32>(0.15, 0.8, 0.5), vec3<f32>(0.2, 0.95, 0.4));
        }
        case 3u: {
            t = array<vec3<f32>, 6>(
                vec3<f32>(1.0, 0.2, 0.18), vec3<f32>(0.95, 0.97, 1.0), vec3<f32>(0.3, 0.5, 1.0),
                vec3<f32>(1.0, 0.2, 0.18), vec3<f32>(0.95, 0.97, 1.0), vec3<f32>(0.3, 0.5, 1.0));
        }
        case 4u: {
            t = array<vec3<f32>, 6>(
                vec3<f32>(1.0, 0.18, 0.15), vec3<f32>(0.95, 0.97, 1.0), vec3<f32>(1.0, 0.18, 0.15),
                vec3<f32>(0.95, 0.97, 1.0), vec3<f32>(1.0, 0.18, 0.15), vec3<f32>(0.95, 0.97, 1.0));
        }
        case 5u: {
            t = array<vec3<f32>, 6>(
                vec3<f32>(1.0, 0.7, 0.85), vec3<f32>(0.6, 1.0, 0.8), vec3<f32>(0.75, 0.7, 1.0),
                vec3<f32>(1.0, 0.95, 0.6), vec3<f32>(0.7, 0.9, 1.0), vec3<f32>(1.0, 0.8, 0.65));
        }
        case 6u: {
            t = array<vec3<f32>, 6>(
                vec3<f32>(1.0, 0.5, 0.1), vec3<f32>(0.62, 0.25, 0.9), vec3<f32>(1.0, 0.5, 0.1),
                vec3<f32>(0.35, 0.95, 0.3), vec3<f32>(1.0, 0.62, 0.2), vec3<f32>(0.62, 0.25, 0.9));
        }
        case 7u: {
            t = array<vec3<f32>, 6>(
                vec3<f32>(1.0, 0.7, 0.2), vec3<f32>(1.0, 0.85, 0.45), vec3<f32>(1.0, 0.5, 0.15),
                vec3<f32>(1.0, 0.95, 0.75), vec3<f32>(1.0, 0.62, 0.2), vec3<f32>(1.0, 0.78, 0.3));
        }
        case 8u: {
            t = array<vec3<f32>, 6>(
                vec3<f32>(1.0, 0.15, 0.1), vec3<f32>(1.0, 0.8, 0.2), vec3<f32>(1.0, 0.15, 0.1),
                vec3<f32>(1.0, 0.55, 0.15), vec3<f32>(1.0, 0.8, 0.2), vec3<f32>(1.0, 0.2, 0.15));
        }
        case 9u: {
            t = array<vec3<f32>, 6>(
                vec3<f32>(0.35, 0.55, 1.0), vec3<f32>(0.92, 0.96, 1.0), vec3<f32>(0.6, 0.8, 1.0),
                vec3<f32>(0.35, 0.55, 1.0), vec3<f32>(0.92, 0.96, 1.0), vec3<f32>(0.5, 0.7, 1.0));
        }
        case 10u: {
            t = array<vec3<f32>, 6>(
                vec3<f32>(1.0, 0.2, 0.2), vec3<f32>(1.0, 0.55, 0.1), vec3<f32>(1.0, 0.92, 0.25),
                vec3<f32>(0.3, 0.95, 0.4), vec3<f32>(0.35, 0.55, 1.0), vec3<f32>(0.7, 0.35, 1.0));
        }
        case 11u: {
            t = array<vec3<f32>, 6>(
                vec3<f32>(0.62, 0.25, 0.9), vec3<f32>(0.3, 0.9, 0.4), vec3<f32>(1.0, 0.8, 0.2),
                vec3<f32>(0.62, 0.25, 0.9), vec3<f32>(0.3, 0.9, 0.4), vec3<f32>(1.0, 0.8, 0.2));
        }
        default: {}
    }
    return t[k];
}

const BULB_R: f32 = 0.0022;
const BULB_REACH: f32 = 0.0042; // the bulb and its halo

// One fairy light `d` away, over the encoded colour `c`, if its night has
// come: each bulb has its own place in the order (`key`), and the calendar
// says how far down the order the lights have got (u.lights).
fn bulb(c: vec3<f32>, d: vec2<f32>, key: vec2<i32>, px: f32) -> vec3<f32> {
    let r = length(d);
    if (r >= BULB_REACH) {
        return c;
    }
    let turn = hash2(key, 8803u);
    if (turn >= u.lights) {
        return c;
    }
    let hue = hash2(key, 8807u);
    var colour = vec3<f32>(1.0, 0.3, 0.22);      // red
    if (hue > 0.75) {
        colour = vec3<f32>(0.42, 0.65, 1.0);     // blue
    } else if (hue > 0.5) {
        colour = vec3<f32>(0.36, 0.95, 0.5);     // green
    } else if (hue > 0.25) {
        colour = vec3<f32>(1.0, 0.76, 0.32);     // amber
    }
    if (u.festival.x > 0.5) {
        colour = festival_bulb(hue);
    }
    // A slow, gentle twinkle, each bulb in its own time.
    let shine = 0.82 + 0.18 * sin(u.time * 1.3 + turn * 251.0);
    let halo = 1.0 - r / BULB_REACH;
    let core = 1.0 - smoothstep(BULB_R - px, BULB_R + px, r);
    return mix(c + colour * (0.3 * halo * halo * shine), colour * shine, core);
}

// Bulbs just under the two slopes of the roof.
fn roof_bulbs(c: vec3<f32>, q: vec2<f32>, px: f32) -> vec3<f32> {
    let k = clamp(round(q.x / 0.0085), -3.0, 3.0);
    let x = k * 0.0085;
    return bulb(c, q - vec2<f32>(x, roof_height(x) - 0.004), vec2<i32>(i32(k), 0), px);
}

// Bulbs on tree `t`, in `rows` strings that climb gently to the right. Only
// the bulb nearest to `q` is looked at: they are too far apart to overlap.
fn tree_bulbs(c: vec3<f32>, q: vec2<f32>, t: vec3<f32>, rows: f32, tree: i32, px: f32) -> vec3<f32> {
    let r = vec2<f32>(q.x - t.x, q.y);
    let row = clamp(round((r.y - 0.25 * r.x) / 0.013) - 1.0, 0.0, rows - 1.0);
    let shift = 0.5 * f32(i32(row) & 1);
    let col = round(r.x / 0.009 - shift);
    let x = (col + shift) * 0.009;
    let y = (row + 1.0) * 0.013 + 0.25 * x;
    // None hangs past the branches.
    if (abs(x) >= t.z * (1.0 - y / t.y)) {
        return c;
    }
    return bulb(c, r - vec2<f32>(x, y), vec2<i32>(i32(col) + 16 * tree, i32(row) + 1), px);
}

// The yard's paint over one stretch's colour `c_in` (in the target's
// encoding): `cabin` is where that stretch's cabin stands (x, foot), and
// `dark` the middle layer's colour, which the yard wears where the near land
// is snow.
fn decorate(c_in: vec3<f32>, p: vec2<f32>, cabin: vec2<f32>, dark: vec3<f32>, px: f32, srgb: bool) -> vec3<f32> {
    let q = p - cabin;
    if (abs(q.x) >= YARD_HW || q.y < -0.02 || q.y > 0.1) {
        return c_in;
    }
    var c = c_in;
    if (u.horizon == 2u) {
        let top = yard_height(q.x);
        // As soft on steep flanks as the land's outline (see land_edge), or
        // a pale fringe of snow would show round the dark shapes.
        let soft = clamp(0.25 * abs(yard_height(q.x + px) - yard_height(q.x - px)), px, 4.0 * px);
        let inside = smoothstep(-px, 0.0, q.y) * (1.0 - smoothstep(top - soft, top + soft, q.y));
        c = mix(c, dark, inside);
    }
    var seen = select(c, pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.2)), srgb);
    seen = window_spill(seen, q, WINDOW_AT, u.window);
    if (u.snow > 0.05) {
        seen = icicles(seen, q, false, 0, u.window, px);
    }
    seen = window_over(seen, q, WINDOW_AT, u.window, px);
    seen = window_motif(seen, q, WINDOW_AT, u.window, px);
    if (u.lights > 0.0) {
        seen = roof_bulbs(seen, q, px);
        seen = tree_bulbs(seen, q, TREE_A, 5.0, 1, px);
        seen = tree_bulbs(seen, q, TREE_B, 3.0, 2, px);
        seen = tree_star(seen, q, TREE_A.xy, 1.0, 0.0, px);
        seen = tree_star(seen, q, TREE_B.xy, 0.7, 2.0, px);
    }
    return to_target(seen, srgb);
}

// Bulbs just under the lodge's two roof slopes.
fn lodge_bulbs(c: vec3<f32>, q: vec2<f32>, px: f32) -> vec3<f32> {
    let k = clamp(round(q.x / 0.0085), -4.0, 4.0);
    let x = k * 0.0085;
    return bulb(c, q - vec2<f32>(x, lodge_roof(x) - 0.004), vec2<i32>(i32(k), 9), px);
}

// The lodge's paint over one stretch's colour `c_in`, as `decorate` does the
// cabin's: `lodge` is where that stretch's lodge stands (x, foot).
fn decorate_lodge(c_in: vec3<f32>, p: vec2<f32>, lodge: vec2<f32>, sm_dy: f32, dark: vec3<f32>, px: f32, srgb: bool) -> vec3<f32> {
    let q = p - lodge;
    if (abs(q.x) >= YARD_HW || q.y < -0.02 || q.y > 0.1) {
        return c_in;
    }
    var c = c_in;
    if (u.horizon == 2u) {
        let top = lodge_height(q.x);
        let soft = clamp(0.25 * abs(lodge_height(q.x + px) - lodge_height(q.x - px)), px, 4.0 * px);
        let inside = smoothstep(-px, 0.0, q.y) * (1.0 - smoothstep(top - soft, top + soft, q.y));
        c = mix(c, dark, inside);
    }
    var seen = select(c, pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.2)), srgb);
    seen = window_spill(seen, q, LODGE_WINDOW_A, u.village);
    seen = window_spill(seen, q, LODGE_WINDOW_B, u.village);
    if (u.snow > 0.05) {
        seen = icicles(seen, q, true, 1, u.village, px);
    }
    seen = window_over(seen, q, LODGE_WINDOW_A, u.village, px);
    seen = window_over(seen, q, LODGE_WINDOW_B, u.village, px);
    if (u.snow > 0.2) {
        seen = snowman(seen, q - vec2<f32>(0.0, sm_dy), u.village, px);
    }
    if (u.lights > 0.0) {
        seen = lodge_bulbs(seen, q, px);
        seen = tree_bulbs(seen, q, LODGE_TREE_A, 4.0, 3, px);
        seen = tree_bulbs(seen, q, LODGE_TREE_B, 3.0, 4, px);
        seen = tree_star(seen, q, LODGE_TREE_A.xy, 0.9, 4.0, px);
        seen = tree_star(seen, q, LODGE_TREE_B.xy, 0.6, 6.0, px);
    }
    return to_target(seen, srgb);
}

// ---- the window's festival picture ---------------------------------------
//
// A small picture in the cabin's window (u.festival.y: 1 heart, 2 shamrock,
// 3 egg, 4 menorah, 5 kinara, 6 candles, 7 crescent, 8 poppy, 9 pi, 10 lantern,
// 11 diya, 12 flower, 13 maple leaf, 14 globe, 15 star), drawn in the pane's
// own units: -1 to 1 across and up, with u.festival.z candles lit.

fn cover(d: f32, aa: f32) -> f32 {
    return 1.0 - smoothstep(-aa, aa, d);
}

fn sd_heart(p_in: vec2<f32>) -> f32 {
    // iq's heart: the tip at the origin, about one unit tall.
    let p = vec2<f32>(abs(p_in.x), p_in.y);
    if (p.y + p.x > 1.0) {
        let a = p - vec2<f32>(0.25, 0.75);
        return sqrt(dot(a, a)) - sqrt(2.0) / 4.0;
    }
    let b = p - vec2<f32>(0.0, 1.0);
    let m = p - 0.5 * max(p.x + p.y, 0.0);
    return sqrt(min(dot(b, b), dot(m, m))) * sign(p.x - p.y);
}

fn sd_star5(p_in: vec2<f32>, r: f32, rf: f32) -> f32 {
    let k1 = vec2<f32>(0.809016994375, -0.587785252292);
    let k2 = vec2<f32>(-k1.x, k1.y);
    var p = vec2<f32>(abs(p_in.x), p_in.y);
    p = p - 2.0 * max(dot(k1, p), 0.0) * k1;
    p = p - 2.0 * max(dot(k2, p), 0.0) * k2;
    p = vec2<f32>(abs(p.x), p.y - r);
    let ba = rf * vec2<f32>(-k1.y, k1.x) - vec2<f32>(0.0, 1.0);
    let h = clamp(dot(p, ba) / dot(ba, ba), 0.0, r);
    return length(p - ba * h) * sign(p.y * ba.x - p.x * ba.y);
}

// A candle flame at `at` in the pane: a bright core in a small glow.
fn pane_flame(c: vec3<f32>, p: vec2<f32>, at: vec2<f32>, aa: f32) -> vec3<f32> {
    let d = (p - at) / vec2<f32>(0.1, 0.17);
    let r = length(d);
    let glow = exp(-r * r * 0.35);
    let core = cover((r - 1.0) * 0.1, aa);
    return mix(c + vec3<f32>(1.0, 0.55, 0.12) * (0.5 * glow), vec3<f32>(1.0, 0.95, 0.7), core);
}

fn window_motif(c_in: vec3<f32>, q: vec2<f32>, at: vec2<f32>, power: f32, px: f32) -> vec3<f32> {
    let kind = u32(u.festival.y + 0.5);
    if (kind == 0u) {
        return c_in;
    }
    let away = q - at;
    let edge = max(abs(away.x), abs(away.y)) - WINDOW_HW;
    if (edge > px) {
        return c_in;
    }
    let pane = 1.0 - smoothstep(-0.5 * px, 0.5 * px, edge);
    let p = away / WINDOW_HW;
    let aa = max(px / WINDOW_HW, 0.05);
    let lit = u.festival.z;
    var c = c_in;
    let dark = vec3<f32>(0.075, 0.042, 0.03) * (0.6 + 0.4 * power);
    switch (kind) {
        case 1u: {   // heart
            let d = sd_heart(vec2<f32>(p.x * 0.78, (p.y + 0.78) * 0.62)) * 1.3;
            c = mix(c, vec3<f32>(0.95, 0.12, 0.3), cover(d, aa));
        }
        case 2u: {   // shamrock
            let d = min(min(length(p - vec2<f32>(0.0, 0.4)) - 0.34, length(p - vec2<f32>(-0.36, -0.02)) - 0.34),
                min(length(p - vec2<f32>(0.36, -0.02)) - 0.34, sd_capsule(p, vec2<f32>(0.0, -0.1), vec2<f32>(0.14, -0.88), 0.07)));
            c = mix(c, vec3<f32>(0.1, 0.62, 0.22), cover(d, aa));
        }
        case 3u: {   // an egg
            let w = 0.62 * (1.0 - 0.2 * p.y);
            let d = (length(vec2<f32>(p.x / w, (p.y + 0.02) / 0.82)) - 1.0) * 0.6;
            var egg = vec3<f32>(0.72, 0.66, 1.0);
            let band = smoothstep(0.1, 0.0, abs(p.y + 0.05 + 0.1 * sin(p.x * 9.0)) - 0.12);
            egg = mix(egg, vec3<f32>(1.0, 0.55, 0.7), band);
            c = mix(c, egg, cover(d, aa));
        }
        case 4u, 5u, 6u, 11u: {   // flames on a dark pane
            c = mix(c, dark, pane);
            if (kind == 4u) {
                // Nine in a row; the helper (the fifth) stands taller and is always lit.
                c = mix(c, vec3<f32>(0.55, 0.42, 0.18), cover(sd_capsule(p, vec2<f32>(-0.84, -0.55), vec2<f32>(0.84, -0.55), 0.06), aa));
                for (var i = 0; i < 9; i++) {
                    let x = -0.84 + 0.21 * f32(i);
                    let tall = i == 4;
                    let top = select(0.0, 0.3, tall);
                    c = mix(c, vec3<f32>(0.85, 0.78, 0.6), cover(sd_capsule(p, vec2<f32>(x, -0.5), vec2<f32>(x, top), 0.045), aa));
                    // From the right: the helper, then the eight in turn.
                    let rank = select(select(7.0 - f32(i), 8.0 - f32(i), i > 4), 0.0, tall);
                    let on = tall || rank < lit;
                    if (on && lit > 0.5) {
                        c = pane_flame(c, p, vec2<f32>(x, top + 0.2), aa);
                    }
                }
            } else if (kind == 5u) {
                // Seven: three red, the black one, three green; lit from the
                // black one out, left and right in turn.
                for (var i = 0; i < 7; i++) {
                    let x = -0.72 + 0.24 * f32(i);
                    var body = select(vec3<f32>(0.1, 0.65, 0.2), vec3<f32>(0.85, 0.1, 0.1), i < 3);
                    if (i == 3) {
                        body = vec3<f32>(0.2, 0.2, 0.22);
                    }
                    c = mix(c, body, cover(sd_capsule(p, vec2<f32>(x, -0.5), vec2<f32>(x, -0.05), 0.07), aa));
                    var rank = 0.0;
                    switch (i) {
                        case 3: { rank = 0.0; }
                        case 0: { rank = 1.0; }
                        case 6: { rank = 2.0; }
                        case 1: { rank = 3.0; }
                        case 5: { rank = 4.0; }
                        case 2: { rank = 5.0; }
                        default: { rank = 6.0; }
                    }
                    if (rank < lit) {
                        c = pane_flame(c, p, vec2<f32>(x, 0.15), aa);
                    }
                }
                c = mix(c, vec3<f32>(0.4, 0.26, 0.1), cover(sd_capsule(p, vec2<f32>(-0.85, -0.55), vec2<f32>(0.85, -0.55), 0.07), aa));
            } else if (kind == 6u) {
                // Four candles (the third rose, the rest purple).
                for (var i = 0; i < 4; i++) {
                    let x = -0.6 + 0.4 * f32(i);
                    let body = select(vec3<f32>(0.55, 0.25, 0.8), vec3<f32>(0.95, 0.45, 0.65), i == 2);
                    c = mix(c, body, cover(sd_capsule(p, vec2<f32>(x, -0.65), vec2<f32>(x, -0.1), 0.1), aa));
                    if (f32(i) < lit) {
                        c = pane_flame(c, p, vec2<f32>(x, 0.12), aa);
                    }
                }
            } else {
                // Three diyas, small clay lamps, each with its flame.
                for (var i = 0; i < 3; i++) {
                    let centre = vec2<f32>(-0.6 + 0.6 * f32(i), -0.45);
                    let a = p - centre;
                    let bowl = max(length(a) - 0.28, a.y);
                    c = mix(c, vec3<f32>(0.8, 0.35, 0.12), cover(bowl, aa));
                    c = pane_flame(c, p, centre + vec2<f32>(0.0, 0.2), aa);
                }
            }
        }
        case 7u: {   // crescent and star on a night-blue pane
            c = mix(c, vec3<f32>(0.04, 0.07, 0.22) * (0.7 + 0.3 * power), pane);
            let d = max(length(p - vec2<f32>(-0.1, 0.0)) - 0.66, -(length(p - vec2<f32>(0.2, 0.1)) - 0.58));
            c = mix(c, vec3<f32>(1.0, 0.9, 0.55), cover(d, aa));
            c = mix(c, vec3<f32>(1.0, 0.95, 0.75), cover(sd_star5(p - vec2<f32>(0.52, 0.2), 0.2, 0.45), aa));
        }
        case 8u: {   // a poppy
            let a = atan2(p.y, p.x);
            let petal = length(p) - (0.66 + 0.08 * cos(5.0 * a));
            c = mix(c, vec3<f32>(0.85, 0.08, 0.08), cover(petal, aa));
            c = mix(c, vec3<f32>(0.08, 0.05, 0.05), cover(length(p) - 0.16, aa));
        }
        case 9u: {   // pi
            let ink = vec3<f32>(0.12, 0.06, 0.04);
            var d = sd_capsule(p, vec2<f32>(-0.75, 0.55), vec2<f32>(0.75, 0.55), 0.11);
            d = min(d, sd_capsule(p, vec2<f32>(-0.36, 0.55), vec2<f32>(-0.46, -0.72), 0.11));
            d = min(d, sd_capsule(p, vec2<f32>(0.3, 0.55), vec2<f32>(0.3, -0.45), 0.11));
            d = min(d, sd_capsule(p, vec2<f32>(0.3, -0.45), vec2<f32>(0.5, -0.72), 0.11));
            c = mix(c, ink, cover(d, aa));
        }
        case 10u: {  // a red lantern
            let body = (length((p - vec2<f32>(0.0, 0.05)) / vec2<f32>(0.58, 0.5)) - 1.0) * 0.5;
            c = mix(c, vec3<f32>(0.9, 0.08, 0.06), cover(body, aa));
            let cap = min(sd_capsule(p, vec2<f32>(-0.18, 0.58), vec2<f32>(0.18, 0.58), 0.07), sd_capsule(p, vec2<f32>(-0.18, -0.5), vec2<f32>(0.18, -0.5), 0.07));
            c = mix(c, vec3<f32>(1.0, 0.8, 0.25), cover(min(cap, sd_capsule(p, vec2<f32>(0.0, -0.55), vec2<f32>(0.0, -0.95), 0.04)), aa));
        }
        case 12u: {  // a flower
            var d = length(p) - 0.2;
            var petals = 1.0;
            for (var k = 0; k < 5; k++) {
                let a = 1.5707963 + 1.2566371 * f32(k);
                petals = min(petals, length(p - 0.45 * vec2<f32>(cos(a), sin(a))) - 0.3);
            }
            c = mix(c, vec3<f32>(1.0, 0.4, 0.62), cover(petals, aa));
            c = mix(c, vec3<f32>(1.0, 0.85, 0.2), cover(d, aa));
        }
        case 13u: {  // a maple leaf
            let a = atan2(p.x, p.y);
            let leaf = length(p - vec2<f32>(0.0, 0.1)) - 0.82 * (0.5 + 0.5 * abs(cos(2.5 * a)));
            c = mix(c, vec3<f32>(0.9, 0.1, 0.08), cover(min(leaf, sd_capsule(p, vec2<f32>(0.0, -0.3), vec2<f32>(0.0, -0.85), 0.06)), aa));
        }
        case 14u: {  // the Earth
            c = mix(c, vec3<f32>(0.03, 0.06, 0.2), pane);
            let ball = length(p) - 0.78;
            c = mix(c, vec3<f32>(0.15, 0.42, 0.95), cover(ball, aa));
            let land = min(length(p - vec2<f32>(-0.25, 0.2)) - 0.3, length(p - vec2<f32>(0.3, -0.2)) - 0.27);
            c = mix(c, vec3<f32>(0.2, 0.72, 0.3), cover(max(land, ball + 0.04), aa));
        }
        default: {   // a star on a blue pane
            c = mix(c, vec3<f32>(0.05, 0.09, 0.32) * (0.7 + 0.3 * power), pane);
            c = mix(c, vec3<f32>(1.0, 1.0, 1.0), cover(sd_star5(p + vec2<f32>(0.0, 0.1), 0.78, 0.42), aa));
        }
    }
    // (Nothing leaves the pane.)
    return mix(c_in, c, pane);
}

// ---- the cosy touches -----------------------------------------------------
//
// Warm light spilling from a window onto the snow, a star on top of each
// Christmas tree, a snowman by the lodge, and smoke curling from the chimneys.

// A pool of the window's warm light on the ground just below `at`, over the
// encoded colour `c`; `q.y` is up from the cabin's foot.
fn window_spill(c: vec3<f32>, q: vec2<f32>, at: vec2<f32>, power: f32) -> vec3<f32> {
    let d = (q - vec2<f32>(at.x, -0.003)) / vec2<f32>(0.034, 0.011);
    let on_ground = 1.0 - smoothstep(-0.003, 0.002, q.y);
    let pool = exp(-dot(d, d)) * on_ground;
    return c + vec3<f32>(0.13, 0.075, 0.025) * (power * pool * (0.55 + 0.45 * min(u.snow * 1.5, 1.0)));
}

// Icicles hanging under a roof's two slopes, once snow lies: thin, tapering,
// pale blue-white, each its own length, longer toward the eaves. `lodge`
// picks the lodge's roof, `key` keeps the two cabins' icicles different, and
// the roof's glow (`warmth`, the window's power) tints them a little warm.
fn icicles(c: vec3<f32>, q: vec2<f32>, lodge: bool, key: i32, warmth: f32, px: f32) -> vec3<f32> {
    let hw = select(CABIN_HW, LODGE_HW, lodge);
    let step_x = 0.0042;
    let k = round(q.x / step_x - 0.5);
    let x = (k + 0.5) * step_x;
    if (abs(x) > hw - 0.002) {
        return c;
    }
    let id = vec2<i32>(i32(k), key);
    if (hash2(id, 9101u) < 0.18) {
        return c;
    }
    let edge = select(roof_height(x), lodge_roof(x), lodge) - 0.0055;
    let reach = (0.0035 + 0.0085 * hash2(id, 9103u)) * (0.45 + 0.55 * abs(x) / hw);
    let t = (edge - q.y) / reach;
    if (t < -0.15 || t > 1.05) {
        return c;
    }
    let half_width = 0.00075 * (1.0 - clamp(t, 0.0, 1.0));
    let cover = (1.0 - smoothstep(half_width - px, half_width + px, abs(q.x - x)))
        * smoothstep(-0.15, 0.05, t) * (1.0 - smoothstep(0.95, 1.05, t));
    let glint = 0.85 + 0.15 * sin(u.time * 2.3 + hash2(id, 9107u) * 40.0);
    let ice = vec3<f32>(0.74, 0.86, 1.0) * glint + vec3<f32>(0.2, 0.1, 0.0) * warmth;
    return mix(c, ice, cover * min(u.snow * 3.0, 1.0) * 0.9);
}

// A four-pointed golden star on the tree whose tip is at `top`, `size` times
// the usual, twinkling in its own time (`salt`), once the lights come on.
fn tree_star(c: vec3<f32>, q: vec2<f32>, top: vec2<f32>, size: f32, salt: f32, px: f32) -> vec3<f32> {
    let d = q - top - vec2<f32>(0.0, 0.0015 * size);
    let reach = 0.014 * size;
    if (abs(d.x) > reach || abs(d.y) > reach) {
        return c;
    }
    let shine = min(u.lights * 3.0, 1.0) * (0.78 + 0.22 * sin(u.time * 1.9 + salt * 3.1));
    let r = length(d);
    let glow = exp(-r * r / (0.0035 * size * 0.0035 * size));
    let cross = exp(-abs(d.x) / (0.0008 * size)) * exp(-abs(d.y) / (0.007 * size))
        + exp(-abs(d.y) / (0.0008 * size)) * exp(-abs(d.x) / (0.007 * size));
    let core = 1.0 - smoothstep(0.0012 * size - px, 0.0012 * size + px, r);
    let gold = vec3<f32>(1.0, 0.86, 0.42);
    return mix(c + gold * (shine * (0.45 * glow + 0.55 * cross)), vec3<f32>(1.0, 0.95, 0.75) * shine, core);
}

// A snowman standing by the lodge's right-hand wall, in the yard's units: pale
// against the dark, with a scarf, a carrot, a hat, and the windows' warm light
// on the side that faces them.
const SNOWMAN_X: f32 = 0.046;   // from the lodge's middle

fn snowman(c: vec3<f32>, q: vec2<f32>, power: f32, px: f32) -> vec3<f32> {
    let p = q - vec2<f32>(SNOWMAN_X, 0.0);
    if (abs(p.x) > 0.011 || p.y < -0.002 || p.y > 0.04) {
        return c;
    }
    let body = min(length(p - vec2<f32>(0.0, 0.0065)) - 0.0075, length(p - vec2<f32>(0.0, 0.0182)) - 0.0056);
    let head = length(p - vec2<f32>(0.0, 0.0262)) - 0.0043;
    let d = min(body, head);
    var col = vec3<f32>(0.74, 0.8, 0.9) * (0.82 + 0.18 * smoothstep(0.0, 0.03, p.y));
    // The windows are to the left.
    col = mix(col, vec3<f32>(1.0, 0.8, 0.52), power * 0.45 * (1.0 - smoothstep(-0.007, 0.004, p.x)));
    let carrot = sd_capsule(p, vec2<f32>(0.002, 0.0258), vec2<f32>(0.0072, 0.0252), 0.0009);
    let scarf = sd_capsule(p, vec2<f32>(-0.0042, 0.0222), vec2<f32>(0.0042, 0.0222), 0.0013);
    let brim = sd_capsule(p, vec2<f32>(-0.0052, 0.0300), vec2<f32>(0.0052, 0.0300), 0.0007);
    let crown = sd_capsule(p, vec2<f32>(0.0, 0.0318), vec2<f32>(0.0, 0.0334), 0.0034);
    let cover = 1.0 - smoothstep(-px, px, d);
    var out = mix(c, col, cover);
    out = mix(out, vec3<f32>(0.95, 0.5, 0.14), 1.0 - smoothstep(-px, px, carrot));
    out = mix(out, vec3<f32>(0.78, 0.1, 0.12), (1.0 - smoothstep(-px, px, scarf)) * 0.95);
    out = mix(out, vec3<f32>(0.04, 0.045, 0.06), 1.0 - smoothstep(-px, px, min(brim, crown)));
    return out;
}

// One chimney's smoke over the cabin's own units: puffs leave the chimney
// top at `base`, rise slowly, grow, thin out and drift with the wind, each a
// sixth of a life behind the last. 0 (clear) to about 0.5.
fn chimney_smoke(q: vec2<f32>, base: vec2<f32>, salt: f32) -> f32 {
    let d0 = q - base;
    if (d0.y < -0.006 || d0.y > 0.17 || abs(d0.x) > 0.11) {
        return 0.0;
    }
    let wind = select(-1.0, 1.0, (u.seed & 1u) == 0u) * (0.7 + 0.3 * sin(u.time * 0.05 + salt));
    var a = 0.0;
    for (var k = 0; k < 11; k++) {
        let age = fract(u.time * 0.055 + f32(k) / 11.0 + salt * 0.37);
        let sway = 0.005 * sin(6.2831853 * (1.6 * age + f32(k) * 0.29 + salt));
        let centre = vec2<f32>(wind * 0.055 * age * age + wind * 0.01 * age + sway, 0.135 * age);
        let r = 0.006 + 0.016 * age;
        let away = d0 - centre;
        let life = smoothstep(0.0, 0.07, age) * (1.0 - age) * (1.0 - age);
        a += 0.3 * life * exp(-dot(away, away) / (r * r));
    }
    return min(a, 0.6);
}

// The smoke of the stretch whose cabin stands at `cabin` and lodge at `lodge`
// (each x, foot), at screen position `p`.
fn smoke_cover(p: vec2<f32>, cabin: vec2<f32>, lodge: vec2<f32>) -> f32 {
    var a = 0.0;
    let q = p - cabin;
    if (abs(q.x) < 0.13 && q.y > 0.04 && q.y < 0.23) {
        a = chimney_smoke(q, vec2<f32>(0.0155, 0.049), 0.0) * min(u.window, 1.0);
    }
    if (u.village > 0.0) {
        let l = p - lodge;
        if (abs(l.x) < 0.13 && l.y > 0.05 && l.y < 0.24) {
            a = max(a, chimney_smoke(l, vec2<f32>(-0.021, 0.060), 2.3) * (0.4 + 0.6 * min(u.village, 1.0)));
        }
    }
    return a;
}

// The smoke over the finished land colour `c` (the target's encoding) at `p`,
// cross-fading with the near land's stretches, and gone before it reaches the
// top of the land's band.
fn smoke_over(c: vec3<f32>, p: vec2<f32>, in: LandOut, srgb: bool) -> vec3<f32> {
    var a = smoke_cover(p, in.cabin.xy, in.lodge.xy);
    if (u.near_fade > 0.0) {
        a = mix(a, smoke_cover(p, in.cabin.zw, in.lodge.zw), u.near_fade);
    }
    a = a * (1.0 - smoothstep(horizon_top() - 0.07, horizon_top() - 0.02, p.y));
    return mix(c, to_target(vec3<f32>(0.74, 0.77, 0.84), srgb), a);
}

// How strongly the aurora lights the land: 0 unless the Realistic look asks
// for it (tree_light), then 1 for soft and 1.8 for rich.
fn light_gain() -> f32 {
    return select(0.0, select(1.0, 1.8, u.tree_light == 2u), u.realism == 1u && u.tree_light > 0u);
}

// The width, in screen heights, of the rim of aurora light along the near
// trees' outline, and how much of it there is at `d` below the outline.
fn rim_width() -> f32 {
    return 0.009 * select(1.0, 1.5, u.tree_light == 2u);
}

fn rim_weight(d: f32) -> f32 {
    let t = 1.0 - clamp(d / rim_width(), 0.0, 1.0);
    return t * t;
}

// The light (linear, added to the near land's colour) at full rim weight:
// the aurora's own colour.
fn rim_light() -> vec3<f32> {
    return u.pal1.rgb * (0.055 * light_gain() * u.brightness);
}

// Colour of land layer `layer` at screen height y: the horizon sky's colour
// `sky_h`, darker the nearer the layer, plus a little of the aurora's light
// `glow`, shading gently darker down the screen. Never pure black.
fn land_tone(layer: i32, y: f32, sky_h: vec3<f32>, glow: vec3<f32>) -> vec3<f32> {
    let shade = 0.6 + 0.4 * smoothstep(0.0, 0.2, y);
    // Mist pools low down on the far and middle layers, toward the haze's
    // colour (see light_gain).
    let mist = sky_h * (0.6 * light_gain() * (1.0 - smoothstep(0.0, 0.07, y)) * f32(layer < 2));
    if (u.horizon == 2u && layer != 1) {
        // Snow: paler than the sky, and it takes the aurora's colour.
        let k = select(2.3, 1.5, layer == 0);
        let drift = 0.45 + 0.55 * smoothstep(0.0, 0.1, y);
        return (sky_h * vec3<f32>(1.15, 1.05, 0.9) + glow * 1.3) * (k * select(drift, shade, layer == 0)) + mist;
    }
    let k = select(select(0.17, 0.36, layer == 1), 0.62, layer == 0);
    let bare = (sky_h + glow) * (k * shade) + mist;
    // Under snow the distant land turns pale: the far hills wholly, the
    // wooded middle layer half, a bare middle mountain wholly (the near land
    // has its own, see snow_cover).
    if (u.snow > 0.0 && u.horizon != 2u && layer < 2) {
        let far = layer == 0;
        let white = snow_light(sky_h, glow) * (select(0.8, 1.5, far) * shade) + mist;
        return mix(bare, white, u.snow * select(0.5, 1.0, far || u.horizon == 1u));
    }
    return bare;
}

// The light snow gives back: the horizon sky's, a little warmer, and more of
// the aurora's than bare land takes.
fn snow_light(sky_h: vec3<f32>, glow: vec3<f32>) -> vec3<f32> {
    return sky_h * vec3<f32>(1.15, 1.05, 0.9) + glow * 1.3;
}

// Whether snow is laid on the near ground (the snowfield already is snow).
fn ground_snows() -> bool {
    return u.snow > 0.0 && u.horizon != 2u;
}

// The near ground's snow at height y.
fn near_snow(y: f32, sky_h: vec3<f32>, glow: vec3<f32>) -> vec3<f32> {
    return snow_light(sky_h, glow) * (2.3 * (0.45 + 0.55 * smoothstep(0.0, 0.1, y)));
}

// How much of a near-layer pixel at height y is snow: all of the ground up to
// `ground`, and a thin cap under the outline `top`, on the trees and roof.
fn snow_cover(y: f32, ground: f32, top: f32, px: f32) -> f32 {
    let lying = 1.0 - smoothstep(ground - px, ground + px, y);
    let cap = 0.9 * (1.0 - smoothstep(0.004, 0.012, top - y));
    return u.snow * max(lying, cap);
}

// The lake at screen height y (below WATER): a blurred mirror of the sky,
// of the aurora above this column (`refl`) and of the far shore.
fn water_tone(y: f32, tops: vec3<f32>, sky_h: vec3<f32>, glow: vec3<f32>, refl: vec3<f32>, px: f32) -> vec3<f32> {
    let depth = WATER - y;
    let ym = WATER + depth;
    // Ripples smear the mirror more the nearer the water is.
    let blur = px + 0.12 * depth;
    var c = (sky_h + glow) * 0.85 + refl * (0.35 + 0.65 * smoothstep(0.0, 0.07, depth));
    c = mix(c, land_tone(0, ym, sky_h, glow) * 0.85, 1.0 - smoothstep(tops.x - blur, tops.x + blur, ym));
    c = mix(c, land_tone(1, ym, sky_h, glow) * 0.85, 1.0 - smoothstep(tops.y - blur, tops.y + blur, ym));
    return c * (0.75 + 0.25 * smoothstep(0.0, WATER, y));
}

// Draw the land over sky colour `c`. `tops` are the layers' heights in this
// column (far, middle, near) and `ws` how soft each one's edge is (half the
// width of its anti-aliasing ramp, at least one pixel `px`); `refl` is the
// aurora's mean colour above this column, which only the lake uses, and `lit` the
// light added to the near land here (its rim).
fn land_over(c_in: vec3<f32>, y: f32, tops: vec3<f32>, ws: vec3<f32>, sky_h: vec3<f32>, glow: vec3<f32>, refl: vec3<f32>, px: f32, lit: vec3<f32>) -> vec3<f32> {
    var c = mix(c_in, land_tone(0, y, sky_h, glow), 1.0 - smoothstep(tops.x - ws.x, tops.x + ws.x, y));
    c = mix(c, land_tone(1, y, sky_h, glow), 1.0 - smoothstep(tops.y - ws.y, tops.y + ws.y, y));
    if (u.horizon == 4u && y < WATER + px) {
        c = mix(c, water_tone(y, tops, sky_h, glow, refl, px), 1.0 - smoothstep(WATER - px, WATER + px, y));
    }
    return mix(c, land_tone(2, y, sky_h, glow) + lit, 1.0 - smoothstep(tops.z - ws.z, tops.z + ws.z, y));
}

// Tone map, encode for 8-bit storage and dither against banding.
fn finish(c_in: vec3<f32>, pos: vec2<f32>) -> vec4<f32> {
    var c = vec3<f32>(1.0) - exp(-c_in * 1.2);
    c = pow(c, vec3<f32>(1.0 / 2.2));
    let dither = (hash2(vec2<i32>(pos), 9001u) - 0.5) / 255.0;
    return vec4<f32>(c + dither, 1.0);
}

// No land reaches this high (screen heights): outside the forest the highest
// is the mountains' main range at 0.28, and the forest's tallest tree stands
// at 0.333 (see land_height). Above it the land blend is skipped, which
// leaves the result unchanged. Both MUST stay above every maximum listed
// there: a lower value would cut the tops off the land.
const HORIZON_TOP: f32 = 0.3;
const FOREST_TOP: f32 = 0.35;

fn horizon_top() -> f32 {
    return select(HORIZON_TOP, FOREST_TOP, u.horizon == 3u);
}

// The efficient mode's sky colour at the horizon, and how strongly the
// aurora's body colour lights its haze and land.
const SKY_LOW: vec3<f32> = vec3<f32>(0.0035, 0.006, 0.013);
const GLOW: f32 = 0.004;

// Screen position in screen heights: x centred, y up from the bottom.
fn screen_pos(uv: vec2<f32>) -> vec2<f32> {
    let aspect = u.res.x / u.res.y;
    return vec2<f32>((uv.x - 0.5) * aspect, 1.0 - uv.y);
}

// The sky moves with the camera; a slight zoom follows camera.y.
fn sky_pos(p: vec2<f32>) -> vec2<f32> {
    let zoom = 1.0 - 0.04 * u.camera.y;
    return vec2<f32>(p.x * zoom + u.camera.x, p.y * zoom + u.camera.y * 0.3);
}

// Where screen column p.x falls on land layer `layer` (0 far, 1 middle,
// 2 near). The far and middle layers' parallax is smaller than the sky's, and
// as the viewpoint travels (u.pan) the far layer slides by 0.22 of that and the
// middle one by half, so the layers move against each other and the sky. The
// near layer does not move at all (a slow creep makes its thin treetops
// shimmer): it stands on the stretch of ground u.near_from, and now and then
// fades to another (see u.near_to). Only the columns pass calls this: it costs
// the scene pass nothing.
fn land_x(p: vec2<f32>, layer: i32) -> f32 {
    if (layer == 2) {
        return p.x + u.near_from;
    }
    let depth = select(0.5, 0.22, layer == 0);
    return p.x + u.camera.x * 0.35 + u.pan * depth;
}

// Where `curtain` is called with these, the far curtain sees the sky
// stretched and shifted.
const FAR_X_SCALE: f32 = 0.8;
const FAR_X_SHIFT: f32 = 3.7;

// Per-column values, one texel per column. The texture is as wide as the
// target; the sky's rows use only its first `u.res.x` texels (one per offscreen
// column), the land's rows all of them (one per target column):
// row 0 = far curtain (xw, edge, patches);
// row 1 = near curtain (xw, edge, patches);
// row 2 = (unused, the height of the tallest land in this column: see
// land_floor; while the near land fades, the lower of its two stretches
// stands for it, since only what is under both hides the sky for sure);
// row 3 = the realistic mode's islands 3 and 4 (see below);
// row 4 = the far, middle and near land's heights;
// row 5 = for the lake, the colour its water mirrors (see mirror_light), and
//         in w, while the near land fades (u.near_fade > 0), the near land's
//         height on the stretch it is fading to (u.near_to).
// The realistic mode has no curtains: in their place in rows 0 and 1 it
// keeps where its first three islands can be seen in this column (see
// island_span: low and high for island 0, then 1, then 2), and in row 3 the
// same for islands 3 and 4.
@fragment
fn fs_columns(in: VsOut) -> @location(0) vec4<f32> {
    let row = i32(in.pos.y);
    if (row < 4 && in.pos.x >= u.res.x) {
        return vec4<f32>(0.0);
    }
    var p: vec2<f32>;
    if (row >= 4) {
        p = screen_pos(in.uv);
    } else {
        p = vec2<f32>((in.pos.x / u.res.x - 0.5) * (u.res.x / u.res.y), 0.0);
    }
    // Rows 6 and 7: the near ground under the trees, on the stretch it is on
    // and the one it is fading to, for the snow that lies on it. (One call for
    // both: each copy of the land is slow to compile.)
    if (row >= 6) {
        if (!ground_snows()) {
            return vec4<f32>(0.0);
        }
        let ground = near_ground(p.x + select(u.near_from, u.near_to, row == 7));
        return vec4<f32>(ground, 0.0, 0.0, 0.0);
    }
    // The land's heights, worked out in one place for all the rows that need
    // them: a copy for each use makes the shader very slow to compile.
    var far = 0.0;
    var middle = 0.0;
    if (row == 2 || row == 4) {
        far = land_height(land_x(p, 0), 0, vec2<f32>(0.0));
        middle = land_height(land_x(p, 1), 1, vec2<f32>(0.0));
    }
    var near = 0.0;
    var near_next = 0.0;
    if (row == 2 || row >= 4) {
        near = near_land(p.x, u.near_from);
        if (u.near_fade > 0.0) {
            near_next = near_land(p.x, u.near_to);
        }
    }
    if (row == 5) {
        var refl = vec3<f32>(0.0);
        if (u.horizon == 4u) {
            refl = mirror_light(p.x);
        }
        return vec4<f32>(refl, near_next);
    }
    if (row == 4) {
        return vec4<f32>(far, middle, near, 0.0);
    }
    if (row == 2) {
        if (u.near_fade > 0.0) {
            near = min(near, near_next);
        }
        return vec4<f32>(0.0, max(far, max(middle, near)), 0.0, 0.0);
    }
    let sky = sky_pos(p);
    if (row == 3) {
        if (u.realism == 1u) {
            return vec4<f32>(island_span(3, p.x), island_span(4, p.x));
        }
        return vec4<f32>(0.0);
    }
    var curtain = vec3<f32>(0.0);
    if (u.realism == 1u) {
        let mid = island_span(1, p.x);
        if (row == 0) {
            curtain = vec3<f32>(island_span(0, p.x), mid.x);
        } else {
            curtain = vec3<f32>(mid.y, island_span(2, p.x));
        }
    } else {
        if (row == 0) {
            curtain = curtain_column(sky.x * FAR_X_SCALE + FAR_X_SHIFT, 0.62, 101u);
        } else {
            curtain = curtain_column(sky.x, 0.40, 211u);
        }
    }
    return vec4<f32>(curtain, 0.0);
}

// What the lake mirrors in the column at screen x: the aurora's mean colour
// up that column, as it is added to the sky. The water is too ruffled to
// show more than that.
fn mirror_light(x: f32) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    for (var i = 0; i < 4; i++) {
        let p = vec2<f32>(x, 0.36 + 0.17 * f32(i));
        if (u.realism == 1u) {
            sum += aurora_at(p);
        } else {
            let sky = sky_pos(p);
            let far = curtain_column(sky.x * FAR_X_SCALE + FAR_X_SHIFT, 0.62, 101u);
            let near = curtain_column(sky.x, 0.40, 211u);
            sum += curtain(sky.y, far, 0.14, 0.35, 2, 101u) + curtain(sky.y, near, 0.20, 0.6, 3, 211u);
        }
    }
    return sum * (0.25 * 0.8 * u.brightness * (0.5 + 0.7 * u.intensity));
}

@group(0) @binding(3) var columns: texture_2d<f32>;

@fragment
fn fs_aurora(in: VsOut) -> @location(0) vec4<f32> {
    let p = screen_pos(in.uv);
    let px = 1.0 / u.res.y;
    let col0 = textureLoad(columns, vec2<i32>(i32(in.pos.x), 0), 0);
    let col1 = textureLoad(columns, vec2<i32>(i32(in.pos.x), 1), 0);
    if (u.realism == 1u) {
        return realistic(in, p, col0, col1);
    }

    // Pixels well inside the land need no sky at all: the land is drawn over
    // them later (see fs_blit), so any dark colour will do.
    let glow = u.pal1.rgb * GLOW * u.brightness;
    if (p.y < horizon_top() + px && p.y <= land_floor(i32(in.pos.x)) - 2.0 * px) {
        return finish(SKY_LOW, in.pos.xy);
    }

    let sky = sky_pos(p);

    // Night sky gradient, a little lighter near the horizon.
    var c = mix(SKY_LOW, vec3<f32>(0.0004, 0.0007, 0.0018), smoothstep(0.0, 0.8, p.y));

    // Stars fade out low in the sky.
    c += vec3<f32>(0.85, 0.9, 1.0) * stars(sky) * smoothstep(0.05, 0.35, p.y);

    // Two curtains: a far, higher, dimmer one and a near, brighter one.
    var aur = curtain(sky.y, col0.xyz, 0.14, 0.35, 2, 101u);
    aur += curtain(sky.y, col1.xyz, 0.20, 0.6, 3, 211u);
    c += aur * u.brightness * (0.5 + 0.7 * u.intensity);

    // Faint aurora light on the haze near the horizon.
    c += glow * (1.0 - smoothstep(0.0, 0.25, p.y));

    return finish(c, in.pos.xy);
}

// How low the land's top is in any of the five columns around column x. The
// upscale blends neighbouring columns, so only pixels this far under the land
// (and so never next to sky) can skip drawing the sky.
fn land_floor(x: i32) -> f32 {
    let last = i32(u.res.x) - 1;
    var low = 9.0;
    for (var k = -2; k <= 2; k++) {
        low = min(low, textureLoad(columns, vec2<i32>(clamp(x + k, 0, last), 2), 0).y);
    }
    return low;
}

// ---- realistic mode ------------------------------------------------------
//
// The aurora is up to five separate "islands": short, thin, vertical
// sheets of light, each standing on its own curve drawn on the "ceiling",
// the horizontal plane at the aurora's lowest altitude (1 unit, roughly
// 100 km). Ceiling coordinates are (x to the right, z away from the viewer),
// with the viewer under the origin.
//
// A view ray at altitude s is above the ceiling point q * s, where q is
// where the ray meets the ceiling. So walking up the ray is walking outward
// along a straight line on the ceiling, and a sheet is seen wherever that
// line crosses its curve; the crossing's s is the altitude it is seen at.
// Each island's curve is a parabola in its own frame, so along the ray its
// distance from the curve is a quadratic in s, and the stretch of the ray
// inside the sheet is found exactly (no stepping, so no stepping artefacts).
// That gives rays that converge overhead, sheets that brighten where the
// line of sight runs along them, and near and far limbs of a bend.
//
// Each island lives for a while in its own part of the sky, growing from
// nothing and fading back to nothing, and is then reborn elsewhere with a
// new shape. They are the same for every pixel, so src/render/islands.rs
// works them out once per frame and they arrive as uniforms.

const R_FOCAL: f32 = 0.9;
const R_PITCH: f32 = 0.5;      // camera looks up by this many radians
const R_GAIN: f32 = 0.55;
const R_RISE: f32 = 0.05;      // how soft a sheet's lower edge is (altitude)
const GLOW_REACH: f32 = 0.6;   // how far an island's glow spreads (ceiling)
const S_LO: f32 = 1.0;         // the sheets' light lies between these
const S_HI: f32 = 2.3;         // altitudes

const ISLANDS: i32 = 5;        // must match MAX_ISLANDS in islands.rs
// Wavenumber of the ripples along an island.
const W1: f32 = 2.3;

// One island at this moment.
struct Island {
    rot: vec2<f32>,    // cos and sin of its heading
    len: f32,          // half-length
    wid: f32,          // half-thickness of the sheet
    lum: f32,          // brightness; 0 when it is away
    amp: f32,          // size of the ripples along it
    phase: f32,        // where the ripples are
    lilt: vec2<f32>,   // the ripple's second harmonic (cosine and sine parts)
    rays: f32,         // 0 smooth glow .. 1 broken up into rays
    drift: f32,        // slides its rays along (and tells islands apart)
    // Its frame has x along it and y across, mirrored (m = -1) if need be
    // so that its parabola bends toward -y, with curvature k >= 0; b is its
    // centre (a point on the ceiling) in that frame.
    b: vec2<f32>,
    m: f32,
    k: f32,
};

// Island `i` as it is now, from the uniforms.
fn load_island(i: i32) -> Island {
    let d = u.islands[i];
    var o: Island;
    o.b = d.place.xy;
    o.rot = d.place.zw;
    o.k = d.shape.x;
    o.m = d.shape.y;
    o.len = d.shape.z;
    o.wid = d.shape.w;
    o.lum = d.look.x;
    o.amp = d.look.y;
    o.phase = d.look.z;
    o.rays = d.look.w;
    o.drift = d.more.x;
    o.lilt = d.more.yz;
    return o;
}

// The ceiling direction `q` of a view ray, in island `o`'s frame: there the
// ray's ceiling point at altitude s is a * s - o.b.
fn island_frame(q: vec2<f32>, o: Island) -> vec2<f32> {
    return vec2<f32>(o.rot.x * q.x + o.rot.y * q.y, o.m * (o.rot.x * q.y - o.rot.y * q.x));
}

// How far that ray stays from the island's curve while it is over the
// island's length: the least and the greatest of its distance g past the
// curve (so the ray comes within r of the curve only if the least is under
// r and the greatest over -r). A ray that is never over the island gives
// (1e9, -1e9).
fn island_gap(a: vec2<f32>, o: Island) -> vec2<f32> {
    // The stretch of the ray that is over the island's length.
    let xr = 1.25 * o.len;
    let ax = select(-1.0, 1.0, a.x >= 0.0) * max(abs(a.x), 1e-5);
    let e0 = (o.b.x - xr) / ax;
    let e1 = (o.b.x + xr) / ax;
    let sa = max(min(e0, e1), S_LO);
    let sb = min(max(e0, e1), S_HI);
    if (sb <= sa) {
        return vec2<f32>(1e9, -1e9);
    }
    // The distance g past the curve at both ends, and where it turns.
    let pa = a * sa - o.b;
    let pb = a * sb - o.b;
    let g0 = pa.y + o.k * pa.x * pa.x;
    let g1 = pb.y + o.k * pb.x * pb.x;
    // g curves upward along the ray, so it is greatest at an end and least
    // at an end or at its turn.
    var least = min(g0, g1);
    let ga = o.k * a.x * a.x + 1e-6;
    let gb = a.y - 2.0 * o.k * a.x * o.b.x;
    let turn = -0.5 * gb / ga;
    if (turn > sa && turn < sb) {
        least = o.k * o.b.x * o.b.x - o.b.y - 0.25 * gb * gb / ga;
    }
    return vec2<f32>(least, max(g0, g1));
}

// Whether that ray passes through the band around the island's curve that
// holds its ripples, thickness and glow. Most rays do not.
fn island_near(a: vec2<f32>, o: Island) -> bool {
    // (island_light takes the sheet as up to 3.5 times thicker.)
    let yr = max(GLOW_REACH, 1.6 * o.amp + 3.5 * o.wid + 0.02);
    let gap = island_gap(a, o);
    return gap.x < yr && gap.y > -yr;
}

// The stretch of the column at screen position x (screen heights, low then
// high) outside which island `i` cannot be seen, so that most pixels can
// skip it after one look. Worked out in the columns pass.
const SPAN_STEPS: i32 = 40;

fn island_span(i: i32, x: f32) -> vec2<f32> {
    var lo = 2.0;
    var hi = -1.0;
    if (u.islands[i].look.x > 0.0) {
        let o = load_island(i);
        for (var j = 0; j < SPAN_STEPS; j++) {
            let y = (f32(j) + 0.5) / f32(SPAN_STEPS);
            let r = ceiling_ray(vec2<f32>(x, y));
            if (r.z > 0.02 && island_near(island_frame(r.xy, o), o)) {
                lo = min(lo, y);
                hi = max(hi, y);
            }
        }
    }
    // The band is far wider than the gap between samples, so none of it is
    // missed; allow a whole step each way for its ends. (If it is seen as
    // two stretches, the dark between them is kept too.)
    return vec2<f32>(lo - 1.0 / f32(SPAN_STEPS), hi + 1.0 / f32(SPAN_STEPS));
}

// 1D value noise in [0, 1).
fn vnoise1(x: f32, salt: u32) -> f32 {
    let fl = floor(x);
    let f = x - fl;
    let i = i32(fl);
    return mix(hash2(vec2<i32>(i, 3), salt), hash2(vec2<i32>(i + 1, 3), salt), f * f * (3.0 - 2.0 * f));
}

// Integral from 0 to d of the sheet's brightness by height above its lower
// edge: a soft rise, a bright foot of scale `h1` and a faint tall tail `h2`.
fn height_int(d_in: f32, h1: f32, h2: f32) -> f32 {
    let d = max(d_in, 0.0);
    return 0.8 * h1 * (1.0 - exp(-d / h1)) + 0.2 * h2 * (1.0 - exp(-d / h2))
        - R_RISE * (1.0 - exp(-d / R_RISE));
}

// Light of a sheet where the line of sight is inside it: around ceiling
// point `q`, from altitude `s_lo` to `s_hi` (`run` before any clipping).
// `rel` is how much sheet the ray passes through.
fn sheet_light(q: vec2<f32>, s_lo: f32, s_hi: f32, run: f32, rel: f32, o: Island) -> vec3<f32> {
    let t = u.time;
    // Bundles of rays that drift along the sheet. They depend on the ceiling
    // point only, so they are vertical in the world.
    let n1 = vnoise(q * 2.3 + vec2<f32>(o.drift * 0.5, -t * 0.045), 421u);
    // Fine rays are set by compass bearing alone, so each is exactly
    // straight. Their spacing follows the distance in octaves, blended, to
    // keep its size on the sheet. Far away they are smaller than a pixel:
    // fade them out.
    let far = dot(q, q);
    let lod = 1.0 - smoothstep(60.0, 300.0, far);
    let lr = 0.5 * log2(max(far, 0.05));
    let oct = floor(lr);
    // A ray that runs along the sheet looks through many rays: blur them.
    let along = smoothstep(0.05, 0.4, run);
    // (The light level leaves them out: its rays are the bundles alone.)
    let fine = select(lod * o.rays * (1.0 - along), 0.0, u.detail == 0u);
    var n2 = 0.5;
    if (fine > 0.02) {
        // (The ray's compass bearing is worked out only here: few pixels
        // need it.)
        let fa = atan2(q.x, q.y) * exp2(oct) * 11.0;
        n2 = mix(vnoise1(fa + o.drift, 422u), vnoise1(2.0 * fa + o.drift, 422u), lr - oct);
        if (u.detail == 2u) {
            // The rich level adds a finer set of rays among them.
            n2 = mix(n2, vnoise1(5.3 * fa - o.drift, 423u), 0.3);
        }
    }
    let b = mix(n1 * mix(1.0, 0.3 + 1.4 * n2, select(lod * o.rays, 0.0, u.detail == 0u)), 0.45, along);
    let rays = mix(0.6, 0.25 + 1.7 * b * b, 0.35 + 0.65 * o.rays);

    // The lower edge undulates gently; bright rays stand taller.
    let edge = 1.13 - 0.13 * mix(n1, 0.5, along);
    if (s_hi <= edge) {
        return vec3<f32>(0.0);
    }
    // Mean brightness over the stretch of altitude inside the sheet.
    let h1 = 0.13 + 0.14 * b;
    let h2 = 0.3 + 0.35 * b;
    let span = max(s_hi - s_lo, 0.008);
    let d = 0.5 * (s_lo + s_hi) - edge;
    // (The last of the tall tail is faded out by S_HI.)
    let vert = (height_int(d + 0.5 * span, h1, h2) - height_int(d - 0.5 * span, h1, h2)) / span
        * (1.0 - smoothstep(S_HI - 0.9, S_HI, 0.5 * (s_lo + s_hi)));

    let dc = max(d, 0.0);
    var col = mix(u.pal0.rgb, u.pal1.rgb, smoothstep(0.0, 0.12, dc) * (1.0 - 0.5 * b));
    col = mix(col, u.pal2.rgb, 0.7 * smoothstep(0.4, 1.1, dc));
    return col * (rays * vert * rel * exp(-far / 90.0));
}

// The two roots of a s^2 + b s + c (a > 0, discriminant `disc` >= 0), low
// then high, in a form that stays exact as a goes to zero.
fn roots(a: f32, b: f32, c: f32, disc: f32) -> vec2<f32> {
    let sq = sqrt(max(disc, 0.0));
    let h = -0.5 * (b + select(-sq, sq, b >= 0.0));
    if (abs(h) < 1e-12) {
        return vec2<f32>(0.0);
    }
    let r1 = h / a;
    let r2 = c / h;
    return vec2<f32>(min(r1, r2), max(r1, r2));
}

// Mean density of a sheet whose density falls linearly from 1 on its curve
// to 0 one half-width away, over the distances t..1 (in half-widths).
fn mean_density(t: f32) -> f32 {
    return select((0.5 - t - 0.5 * t * t) / (1.0 - t), 0.5 * (1.0 - t), t >= 0.0);
}

// A view ray in an island's own frame (x along the island, y across). There
// the ray's ceiling point at altitude s is a * s - b, and its distance past
// the island's smooth curve is g(s) = y + k x^2, the quadratic
// ga s^2 + gb s + gc with ga > 0.
struct Sight {
    q: vec2<f32>,      // where the ray meets the ceiling
    path: f32,         // the ray's length per unit of altitude
    a: vec2<f32>,
    ga: f32,
    gb: f32,
    gc: f32,
    s0: vec2<f32>,     // altitudes at which the ray meets the smooth curve
    wid: f32,          // the sheet's half-thickness as this ray sees it
    amp: f32,          // and the size of its ripples
    rippled: f32,      // 1 where the ripples are drawn .. 0 where smoothed away
};

// Light from one stretch (altitudes lo..hi) of the ray inside the sheet,
// found from the ripple as it is at crossing `j` (altitude s1). `dens` is
// the sheet's density along the ray.
fn stretch_light(lo: f32, hi: f32, j: i32, s1: f32, dens: f32, v: Sight, o: Island) -> vec3<f32> {
    let clo = max(lo, S_LO);
    let chi = min(hi, S_HI);
    if (chi <= clo) {
        return vec3<f32>(0.0);
    }
    let sc = 0.5 * (clo + chi);
    // The two crossings each have their own picture of the ripple; between
    // them, pass smoothly from one picture to the other.
    // (A ray that only grazes the curve has one picture, j = 2.)
    let side = smoothstep(0.25, 0.75, (sc - v.s0.x) / max(v.s0.y - v.s0.x, 1e-4));
    let share = select(select(1.0 - side, side, j == 1), 1.0, j == 2);
    // That picture of the ripple holds only near where it was taken.
    let trust = 1.0 - v.rippled * smoothstep(0.7, 1.5, W1 * abs(v.a.x) * (abs(sc - s1) + 0.25 * (chi - clo)));
    // Ends that fade out, and brighter and dimmer stretches between.
    let xc = (v.a.x * sc - o.b.x) / o.len;
    // Nor can a ripple carry the sheet further than its own size from the
    // smooth curve (this also keeps the sheet inside the band that
    // `island_near` tests).
    let off = abs((v.ga * sc + v.gb) * sc + v.gc) - v.wid;
    let win = max(1.0 - xc * xc, 0.0) * trust * share * (1.0 - smoothstep(1.1 * v.amp, 1.6 * v.amp + 0.02, off));
    if (win <= 0.0) {
        return vec3<f32>(0.0);
    }
    let knots = 0.6 + 0.4 * sin(3.1 * xc + 0.6 * o.drift);
    // How many sheet-thicknesses the ray passes through; a sheet seen
    // edge-on would be many times brighter, so ease that off.
    let thick = dens * (chi - clo);
    let rel = thick / (1.0 + 0.45 * thick / o.lum) * win * win * knots;
    return sheet_light(v.q * sc, clo, chi, hi - lo, rel, o);
}

// Light of the sheet around crossing `j` (0 on the ray's way in toward the
// island's bend, 1 on its way out, 2 where it only comes near).
fn crossing_light(j: i32, v: Sight, o: Island) -> vec3<f32> {
    let s1 = select(v.s0.x, v.s0.y, j == 1);
    let ax = v.a.x;
    let x1 = ax * s1 - o.b.x;
    // (The ripple can shift the crossing, but not by more than this before
    // `trust` has faded it out.)
    if (abs(x1) > o.len + 0.66 || abs(s1 - 0.5 * (S_LO + S_HI)) * W1 * abs(ax) > 0.5 * (S_HI - S_LO) * W1 * abs(ax) + 1.5) {
        return vec3<f32>(0.0);
    }
    // The curve ripples sideways there. Take the ripple along the ray as
    // its value, slope and curvature at that point, which keeps g a
    // quadratic (wa s^2 + wb s + wc, turned over if need be so that wa > 0:
    // only |g| matters).
    // The ripple is a wave and its second harmonic:
    // sin(r) + lilt.x sin(2r) + lilt.y cos(2r).
    let r = W1 * x1 + o.phase;
    let sr = sin(r);
    let cr = cos(r);
    let s2 = 2.0 * sr * cr;
    let c2 = 1.0 - 2.0 * sr * sr;
    let har = o.lilt.x * s2 + o.lilt.y * c2;
    // (Times m, so that it stays put on the sky when the frame is mirrored
    // as the bend changes sides.)
    let rip = v.amp * o.m;
    let n0 = rip * (sr + har);
    let n1 = rip * W1 * (cr + 2.0 * (o.lilt.x * c2 - o.lilt.y * s2)) * ax;
    let n2 = -0.5 * rip * W1 * W1 * (sr + 4.0 * har) * ax * ax;
    var wa = v.ga - n2;
    let flip = select(1.0, -1.0, wa < 0.0);
    wa = max(abs(wa), 1e-6);
    let wb = flip * (v.gb - n1 + 2.0 * n2 * s1);
    let wc = flip * (v.gc - n0 + n1 * s1 - n2 * s1 * s1);
    let low = wc - 0.25 * wb * wb / wa;   // g's least value on the ray
    if (low >= v.wid) {
        return vec3<f32>(0.0);
    }
    // The ray is inside the sheet while |g| < wid: one stretch, or two with
    // a gap where it has passed right through.
    let out = roots(wa, wb, wc - v.wid, wb * wb - 4.0 * wa * (wc - v.wid));
    let dens = mean_density(max(low, -v.wid) / v.wid) * v.path / v.wid * o.lum;
    let dm = wb * wb - 4.0 * wa * (wc + v.wid);
    if (dm <= 0.0) {
        return stretch_light(out.x, out.y, j, s1, dens, v, o);
    }
    let gap = roots(wa, wb, wc + v.wid, dm);
    return stretch_light(out.x, gap.x, j, s1, dens, v, o)
        + stretch_light(gap.y, out.y, j, s1, dens, v, o);
}

// Light of island `o` along the view ray that meets the ceiling at `q`
// (`path` is the ray's length per unit of altitude). The glow around the
// island is added to `halo`.
// (Nothing below is a loop: with this shader compiler a loop costs more
// than its body written out.)
fn island_light(q: vec2<f32>, path: f32, o: Island, halo: ptr<function, f32>) -> vec3<f32> {
    var v: Sight;
    v.q = q;
    v.path = path;
    v.a = island_frame(q, o);
    let a = v.a;
    let gap = island_gap(a, o);
    let yr = max(GLOW_REACH, 1.6 * o.amp + 3.5 * o.wid + 0.02);
    if (gap.x >= yr || gap.y <= -yr) {
        return vec3<f32>(0.0);
    }
    let b = o.b;
    let k = o.k;
    // Seen end-on, a rippled sheet is all knife edges, and the ripple
    // cannot be followed far along the ray (see `trust`): there, take the
    // sheet as thicker than it is, and as smooth.
    let obl = a.x * a.x / dot(a, a);
    v.wid = o.wid * (1.0 + 2.5 * obl);
    v.rippled = 1.0 - smoothstep(0.2, 0.65, obl);
    v.amp = o.amp * v.rippled;
    v.ga = k * a.x * a.x + 1e-6;
    v.gb = a.y - 2.0 * k * a.x * b.x;
    v.gc = k * b.x * b.x - b.y;

    // A soft glow around the whole island, taken at one altitude.
    let pg = a * 1.2 - b;
    let xg = pg.x / (1.25 * o.len);
    let dg = (pg.y + k * pg.x * pg.x) / GLOW_REACH;
    let wg = max(1.0 - xg * xg, 0.0) * max(1.0 - dg * dg, 0.0);
    *halo += o.lum * wg * wg * wg;

    // The sheet itself keeps closer to the curve than the glow does (see
    // `off` in stretch_light): most rays that pass through the glow miss it.
    let reach = 1.6 * v.amp + v.wid + 0.02;
    if (gap.x >= reach || gap.y <= -reach) {
        return vec3<f32>(0.0);
    }

    // Where the ray meets the smooth curve (or comes nearest to it, at
    // altitude `turn`): on its way in toward the bend, and on its way out.
    let turn = -0.5 * v.gb / v.ga;
    let d0 = v.gb * v.gb - 4.0 * v.ga * v.gc;
    v.s0 = vec2<f32>(turn);
    if (d0 <= 0.0) {
        return crossing_light(2, v, o);
    }
    v.s0 = roots(v.ga, v.gb, v.gc, d0);
    return crossing_light(0, v, o) + crossing_light(1, v, o);
}

// Where the view ray through screen point `p` meets the ceiling (xy), and
// the sine of its elevation (z). Rays at or below the horizon give z = 0.
fn ceiling_ray(p: vec2<f32>) -> vec3<f32> {
    let sx = p.x + u.camera.x * 0.5;
    let sy = p.y - 0.5;
    let pitch = R_PITCH + u.camera.y * 0.1;
    let cp = cos(pitch);
    let sp = sin(pitch);
    let up = sy * cp + R_FOCAL * sp;
    let fwd = R_FOCAL * cp - sy * sp;
    let e = max(up, 0.0) / length(vec3<f32>(sx, up, fwd));
    return vec3<f32>(vec2<f32>(sx, fwd) / max(up, 1e-4), e);
}

// Turn the islands' summed light and glow into the aurora's colour.
fn aurora_tone(light: vec3<f32>, halo: f32, e: f32) -> vec3<f32> {
    var aur = light / (1.0 + 0.5 * dot(light, vec3<f32>(0.3, 0.6, 0.1)));
    aur += u.pal1.rgb * (0.16 * halo / (1.0 + 0.5 * halo));
    // Dimmed by the thick air just above the horizon.
    return aur * (R_GAIN * smoothstep(0.02, 0.16, e));
}

// The aurora at screen point `p`, with the islands worked out on the spot:
// for the columns pass only.
fn aurora_at(p: vec2<f32>) -> vec3<f32> {
    let r = ceiling_ray(p);
    if (r.z <= 0.02) {
        return vec3<f32>(0.0);
    }
    let q = r.xy;
    let qq = dot(q, q);
    var halo = 0.0;
    var light = vec3<f32>(0.0);
    for (var i = 0; i < ISLANDS; i++) {
        if (u.islands[i].look.x > 0.0) {
            light += island_light(q, sqrt(qq + 1.0), load_island(i), &halo);
        }
    }
    return aurora_tone(light, halo, r.z);
}

// Island `i`'s light at a pixel at screen height y, where `span` is the
// stretch of the pixel's column in which the island can be seen.
fn island_pixel(i: i32, span: vec2<f32>, y: f32, q: vec2<f32>, path: f32, halo: ptr<function, f32>) -> vec3<f32> {
    if (y < span.x || y > span.y) {
        return vec3<f32>(0.0);
    }
    return island_light(q, path, load_island(i), halo);
}

fn sky_real(e: f32) -> vec3<f32> {
    return mix(vec3<f32>(0.010, 0.020, 0.045), vec3<f32>(0.0025, 0.005, 0.020), smoothstep(0.0, 0.6, e));
}

fn realistic(in: VsOut, p: vec2<f32>, col0: vec4<f32>, col1: vec4<f32>) -> vec4<f32> {
    let px = 1.0 / u.res.y;
    let sky_h = sky_real(0.0);
    // The aurora's light on the haze and the land.
    let glow = u.pal1.rgb * 0.008 * u.brightness;

    // Pixels well inside the land need no sky at all (see fs_aurora).
    let x = i32(in.pos.x);
    if (p.y < horizon_top() + px && p.y <= land_floor(x) - 2.0 * px) {
        return finish(sky_h, in.pos.xy);
    }

    let r = ceiling_ray(p);
    let e = r.z;
    var c = sky_real(e) + glow * 1.6 * exp(-e / 0.1);
    var lum = 0.0;
    if (e > 0.02) {
        let q = r.xy;
        let qq = dot(q, q);
        let path = sqrt(qq + 1.0);
        var halo = 0.0;
        var light = vec3<f32>(0.0);
        // (Written out, not looped: a loop costs every pixel of the sky
        // more than these tests do.)
        light += island_pixel(0, col0.xy, p.y, q, path, &halo);
        light += island_pixel(1, vec2<f32>(col0.z, col1.x), p.y, q, path, &halo);
        light += island_pixel(2, col1.yz, p.y, q, path, &halo);
        if (u.islands[3].look.x > 0.0 || u.islands[4].look.x > 0.0) {
            let more = textureLoad(columns, vec2<i32>(x, 3), 0);
            light += island_pixel(3, more.xy, p.y, q, path, &halo);
            light += island_pixel(4, more.zw, p.y, q, path, &halo);
        }
        let aur = aurora_tone(light, halo, e);
        lum = dot(aur, vec3<f32>(0.3, 0.6, 0.1));
        c += aur * u.brightness * (0.5 + 0.7 * u.intensity);
    }
    let sky = sky_pos(p);
    c += vec3<f32>(0.85, 0.9, 1.0) * stars(sky) * smoothstep(0.05, 0.3, p.y) * (1.0 - clamp(lum * 1.5, 0.0, 0.8));

    return finish(c, in.pos.xy);
}

// ---- upscale, and the land -------------------------------------------

// Distinct binding numbers from the uniform so the module has no clashes.
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var src_samp: sampler;
@group(0) @binding(4) var land_cols: texture_2d<f32>;

// Where the land's band ends and the plain sky begins (screen heights). A
// little above the highest land (horizon_top), so the band holds every pixel
// the land can touch at any target size.
fn band_top() -> f32 {
    return horizon_top() + 0.02;
}

// A rectangle across the whole target from screen height `lo` to `hi` (up
// from the bottom), as two triangles; `uv` is as in vs_fullscreen. Corner `k`
// of a triangle pair is given by index `i`.
fn band_corner(i: u32) -> u32 {
    var corner = array<u32, 6>(0u, 1u, 2u, 2u, 1u, 3u);
    return corner[i];
}

fn band_vertex(i: u32, lo: f32, hi: f32) -> VsOut {
    let k = band_corner(i);
    let cx = f32(k & 1u) * 2.0 - 1.0;
    let cy = mix(lo, hi, f32(k >> 1u)) * 2.0 - 1.0;
    var out: VsOut;
    out.pos = vec4<f32>(cx, cy, 0.0, 1.0);
    out.uv = vec2<f32>((cx + 1.0) * 0.5, (1.0 - cy) * 0.5);
    return out;
}

// The sky's part of the picture: from the band's top up.
@vertex
fn vs_sky(@builtin(vertex_index) i: u32) -> VsOut {
    return band_vertex(i, band_top(), 1.0);
}

@fragment
fn fs_blit(in: VsOut) -> @location(0) vec4<f32> {
    return vec4<f32>(textureSample(src_tex, src_samp, in.uv).rgb, 1.0);
}

// For *Srgb targets the hardware encodes on write, so decode first.
@fragment
fn fs_blit_srgb(in: VsOut) -> @location(0) vec4<f32> {
    let c = textureSample(src_tex, src_samp, in.uv).rgb;
    return vec4<f32>(pow(c, vec3<f32>(2.2)), 1.0);
}

// finish()'s tone map and encoding, without the dither.
fn encode(c: vec3<f32>) -> vec3<f32> {
    return pow(vec3<f32>(1.0) - exp(-c * 1.2), vec3<f32>(1.0 / 2.2));
}

// Its inverse (only the land's thin edge band needs it).
fn decode(c: vec3<f32>) -> vec3<f32> {
    let t = pow(clamp(c, vec3<f32>(0.0), vec3<f32>(0.998)), vec3<f32>(2.2));
    return -log(vec3<f32>(1.0) - t) / 1.2;
}

// The horizon haze's colour and the aurora's light on it, as the land is
// lit by them.
fn land_light() -> array<vec3<f32>, 2> {
    let real = u.realism == 1u;
    return array<vec3<f32>, 2>(
        select(SKY_LOW, sky_real(0.0), real),
        u.pal1.rgb * select(GLOW, 0.008, real) * u.brightness,
    );
}

// The land's band is drawn as this many strips, one above the other (see
// vs_land). It must match LAND_STRIPS in src/render/mod.rs.
const LAND_STRIPS: u32 = 32u;

// What the land's band hands its pixels: each layer's colour where it is solid
// ground, which depends only on the height and so is worked out at the strips'
// corners and blended between (the colour changes slowly, so 32 strips are
// indistinguishable from per pixel); and how far one step of dither moves that
// colour in the output. Only pixels within a few pixels of a layer's outline
// (see land_edge) need more than these.
struct LandOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) tone0: vec3<f32>,
    @location(2) tone1: vec3<f32>,
    @location(3) tone2: vec3<f32>,
    @location(4) grain0: vec3<f32>,
    @location(5) grain1: vec3<f32>,
    @location(6) grain2: vec3<f32>,
    // How much the near land's colour rises at full rim light (see rim_light).
    @location(7) rim: vec3<f32>,
    // Where the cabin stands (x, foot) on the stretch the near land is on,
    // then on the one it is fading to (zeroes when there is no cabin).
    @location(8) cabin: vec4<f32>,
    // The same for the village's lodge (zeroes when there is none).
    @location(11) lodge: vec4<f32>,
    // How far the ground at the snowman's place stands above the lodge's foot,
    // for the from and the to stretch.
    @location(12) snowman_dy: vec2<f32>,
    // The near ground's snow as the target stores it, and its dither step
    // (zeroes when none lies).
    @location(9) snow: vec3<f32>,
    @location(10) snow_grain: vec3<f32>,
};

// Layer `layer`'s colour at height y as the target stores it. A *Srgb target
// encodes on write, so it is handed the decoded colour (which is just the tone
// map: the gamma cancels).
fn strip_tone(layer: i32, y: f32, light: array<vec3<f32>, 2>, srgb: bool) -> vec3<f32> {
    let lin = land_tone(layer, y, light[0], light[1]);
    return select(encode(lin), vec3<f32>(1.0) - exp(-lin * 1.2), srgb);
}

// How far one step of dither moves that colour in the output: nothing extra
// on a plain target, proportionally more through a *Srgb target's decode.
fn strip_grain(layer: i32, y: f32, light: array<vec3<f32>, 2>, srgb: bool) -> vec3<f32> {
    let enc = encode(land_tone(layer, y, light[0], light[1]));
    return select(vec3<f32>(1.0), 2.2 * pow(enc, vec3<f32>(1.2)), srgb);
}

fn land_vertex(i: u32, srgb: bool) -> LandOut {
    let strip = i / 6u;
    let k = band_corner(i % 6u);
    let top = band_top();
    let lo = top * f32(strip) / f32(LAND_STRIPS);
    let hi = top * f32(strip + 1u) / f32(LAND_STRIPS);
    let v = band_vertex(i % 6u, lo, hi);
    let y = select(lo, hi, (k >> 1u) == 1u);
    let light = land_light();
    var out: LandOut;
    out.pos = v.pos;
    out.uv = v.uv;
    out.tone0 = strip_tone(0, y, light, srgb);
    out.tone1 = strip_tone(1, y, light, srgb);
    out.tone2 = strip_tone(2, y, light, srgb);
    out.grain0 = strip_grain(0, y, light, srgb);
    out.grain1 = strip_grain(1, y, light, srgb);
    out.grain2 = strip_grain(2, y, light, srgb);
    let rimmed = land_tone(2, y, light[0], light[1]) + rim_light();
    out.rim = select(encode(rimmed), vec3<f32>(1.0) - exp(-rimmed * 1.2), srgb) - out.tone2;
    out.snow = vec3<f32>(0.0);
    out.snow_grain = vec3<f32>(0.0);
    if (ground_snows()) {
        let white = near_snow(y, light[0], light[1]);
        out.snow = select(encode(white), vec3<f32>(1.0) - exp(-white * 1.2), srgb);
        out.snow_grain = select(vec3<f32>(1.0), 2.2 * pow(encode(white), vec3<f32>(1.2)), srgb);
    }
    out.cabin = vec4<f32>(0.0);
    if (u.window > 0.0) {
        let from_x = cabin_x(u.near_from);
        let to_x = cabin_x(u.near_to);
        out.cabin = vec4<f32>(from_x, near_ground(from_x + u.near_from), to_x, near_ground(to_x + u.near_to));
    }
    out.lodge = vec4<f32>(0.0);
    out.snowman_dy = vec2<f32>(0.0);
    if (u.window > 0.0 && u.village > 0.0) {
        let from_x = lodge_x(cabin_x(u.near_from));
        let to_x = lodge_x(cabin_x(u.near_to));
        out.lodge = vec4<f32>(from_x, near_ground(from_x + u.near_from), to_x, near_ground(to_x + u.near_to));
        out.snowman_dy = vec2<f32>(
            near_ground(from_x + SNOWMAN_X + u.near_from) - out.lodge.y,
            near_ground(to_x + SNOWMAN_X + u.near_to) - out.lodge.w);
    }
    return out;
}

// The land's band: from the bottom up to where the sky's part begins.
@vertex
fn vs_land(@builtin(vertex_index) i: u32) -> LandOut {
    return land_vertex(i, false);
}

@vertex
fn vs_land_srgb(@builtin(vertex_index) i: u32) -> LandOut {
    return land_vertex(i, true);
}

// The far, middle and near land's heights in column x: the near land on the
// stretch it is fading to when `alt` (only meaningful while u.near_fade > 0).
fn land_tops_at(x: i32, alt: bool) -> vec3<f32> {
    var tops = textureLoad(land_cols, vec2<i32>(x, 4), 0).xyz;
    if (alt) {
        tops.z = textureLoad(land_cols, vec2<i32>(x, 5), 0).w;
    }
    return tops;
}

// The near ground's height in column x (see rows 6 and 7 of fs_columns).
fn ground_at(x: i32, alt: bool) -> f32 {
    return textureLoad(land_cols, vec2<i32>(x, select(6, 7, alt)), 0).x;
}

// The near layer's colour (linear) with a share `cover` of snow over `dark`,
// mixed as the target stores colours, so that it matches the solid ground's
// (see land_color) exactly.
fn snowed(dark: vec3<f32>, white: vec3<f32>, cover: f32, srgb: bool) -> vec3<f32> {
    var a = encode(dark);
    var b = encode(white);
    if (srgb) {
        a = pow(a, vec3<f32>(2.2));
        b = pow(b, vec3<f32>(2.2));
    }
    var c = mix(a, b, cover);
    if (srgb) {
        c = pow(c, vec3<f32>(1.0 / 2.2));
    }
    return decode(c);
}

// The picture at `uv` where the land is not simply solid near ground: the
// sky, upscaled from the offscreen texture, with the land drawn over it at
// this pixel's own resolution (encoded, without dither where the sky shows).
// `tops` are the layers' heights in this column, `x` the column and `px` one
// target pixel in screen heights; `alt` says `tops` has the near land on the
// stretch it is fading to.
fn land_edge(uv: vec2<f32>, p: vec2<f32>, x: i32, last: i32, tops: vec3<f32>, px: f32, dither: f32, alt: bool, srgb: bool) -> vec3<f32> {
    let light = land_light();
    // The rim of aurora light just under the near trees' outline.
    var lit = rim_light() * rim_weight(tops.z - p.y);
    if (ground_snows()) {
        let cover = snow_cover(p.y, ground_at(x, alt), tops.z, px);
        let bare = land_tone(2, p.y, light[0], light[1]);
        lit = snowed(bare + lit, near_snow(p.y, light[0], light[1]), cover, srgb) - bare;
    }
    // A steep flank moves up or down by several pixels per column, so its
    // anti-aliasing ramp must be as tall as the step or it would saw.
    let run = abs(land_tops_at(min(x + 1, last), alt) - land_tops_at(max(x - 1, 0), alt));
    let ws = clamp(0.25 * run, vec3<f32>(px), vec3<f32>(4.0 * px));
    var refl = vec3<f32>(0.0);
    if (u.horizon == 4u) {
        refl = textureLoad(land_cols, vec2<i32>(x, 5), 0).xyz;
    }

    // Under a layer's solid part, or under the lake's surface, nothing behind
    // shows, so the sky is not even read.
    let solid = max(max(tops.x - ws.x, tops.y - ws.y), tops.z - ws.z);
    if (p.y <= solid || (u.horizon == 4u && p.y < WATER - px)) {
        return encode(land_over(vec3<f32>(0.0), p.y, tops, ws, light[0], light[1], refl, px, lit)) + dither;
    }
    let sky = textureSampleLevel(src_tex, src_samp, uv, 0.0).rgb;
    return encode(land_over(decode(sky), p.y, tops, ws, light[0], light[1], refl, px, lit));
}

// The band's colour at this pixel, in the target's own encoding, with the near
// land standing as `tops` says (on the stretch it is fading to when `alt`).
// This is the picture one stretch makes on its own, built by the rule a hold
// uses, so a fade starts and ends without a step: the fade's picture is a mix
// of two of these.
fn land_color(in: LandOut, p: vec2<f32>, x: i32, last: i32, tops: vec3<f32>, px: f32, dither: f32, alt: bool, srgb: bool) -> vec3<f32> {
    // Nearly all of the band is one layer's solid ground, which hides all
    // else, so its colour from the vertex stage is the answer. An edge's
    // ramp is at most 4 pixels (see land_edge), so only pixels within that
    // of a layer's outline need more.
    let m = 4.0 * px;
    if (p.y <= tops.z - m) {
        // Under the outline, within the rim's width, the aurora's light.
        let rim = select(0.0, rim_weight(tops.z - p.y), light_gain() > 0.0);
        if (!ground_snows()) {
            return in.tone2 + in.rim * rim + in.grain2 * dither;
        }
        let cover = snow_cover(p.y, ground_at(x, alt), tops.z, px);
        return mix(in.tone2 + in.rim * rim, in.snow, cover)
            + mix(in.grain2, in.snow_grain, cover) * dither;
    }
    // Past the near layer's ramp the middle and far layers show; the lake's
    // surface (drawn over both) is the exception.
    if (p.y >= tops.z + m && (u.horizon != 4u || p.y >= WATER + m)) {
        if (p.y <= tops.y - m) {
            return in.tone1 + in.grain1 * dither;
        }
        if (p.y >= tops.y + m && p.y <= tops.x - m) {
            return in.tone0 + in.grain0 * dither;
        }
    }
    let c = land_edge(in.uv, p, x, last, tops, px, dither, alt, srgb);
    return select(c, pow(c, vec3<f32>(2.2)), srgb);
}

fn land_pixel(in: LandOut, srgb: bool) -> vec4<f32> {
    let p = screen_pos(in.uv);
    let dims = textureDimensions(land_cols);
    // One target pixel, in screen heights.
    let px = (u.res.x / u.res.y) / f32(dims.x);
    if (p.y >= horizon_top() + px) {
        let c = textureSampleLevel(src_tex, src_samp, in.uv, 0.0).rgb;
        return vec4<f32>(select(c, pow(c, vec3<f32>(2.2)), srgb), 1.0);
    }
    let last = i32(dims.x) - 1;
    let x = clamp(i32(in.uv.x * f32(dims.x)), 0, last);
    let tops = land_tops_at(x, false);
    // While the near land fades, its height on the stretch it is fading to.
    let fading = u.near_fade > 0.0;
    var tops_to = tops;
    if (fading) {
        tops_to = land_tops_at(x, true);
    }
    // Well above every layer (an edge's ramp is at most 4 pixels, see
    // land_edge) the picture is just the sky.
    if (p.y >= max(max(tops.x, tops.y), max(tops.z, tops_to.z)) + 4.0 * px) {
        let sky = textureSampleLevel(src_tex, src_samp, in.uv, 0.0).rgb;
        var above = select(sky, pow(sky, vec3<f32>(2.2)), srgb);
        // (The chimneys' smoke rises above the land's tops.)
        if (u.window > 0.0) {
            above = smoke_over(above, p.xy, in, srgb);
        }
        return vec4<f32>(above, 1.0);
    }
    let dither = (hash2(vec2<i32>(in.pos.xy), 9001u) - 0.5) / 255.0;
    var c = land_color(in, p.xy, x, last, tops, px, dither, false, srgb);
    if (u.window > 0.0) {
        c = decorate(c, p.xy, in.cabin.xy, in.tone1, px, srgb);
        if (u.village > 0.0) {
            c = decorate_lodge(c, p.xy, in.lodge.xy, in.snowman_dy.x, in.tone1, px, srgb);
        }
    }
    // While the near land fades, the picture is a mix of the two stretches'
    // pictures: everything but the near layer is the same in both, so this is
    // the near layer's coverage fading from one to the other.
    if (fading) {
        var next = land_color(in, p.xy, x, last, tops_to, px, dither, true, srgb);
        if (u.window > 0.0) {
            next = decorate(next, p.xy, in.cabin.zw, in.tone1, px, srgb);
            if (u.village > 0.0) {
                next = decorate_lodge(next, p.xy, in.lodge.zw, in.snowman_dy.y, in.tone1, px, srgb);
            }
        }
        c = mix(c, next, u.near_fade);
    }
    if (u.window > 0.0) {
        c = smoke_over(c, p.xy, in, srgb);
    }
    return vec4<f32>(c, 1.0);
}

@fragment
fn fs_land_blit(in: LandOut) -> @location(0) vec4<f32> {
    return land_pixel(in, false);
}

@fragment
fn fs_land_blit_srgb(in: LandOut) -> @location(0) vec4<f32> {
    return land_pixel(in, true);
}

// ---- the shooting star -----------------------------------------------
//
// Its own small draw over the finished picture, only while one is in flight.
// It is drawn at the target's own resolution to stay a fine line (in the small
// offscreen sky it was either thick or beaded), and apart from the other
// shaders so that it adds nothing to them.

// A rectangle just around the head and its trail, with room for
// their glow even on the tiny preview pane.
@vertex
fn vs_meteor(@builtin(vertex_index) i: u32) -> VsOut {
    let aspect = u.res.x / u.res.y;
    let start = vec2<f32>(u.meteor_place.x * aspect, u.meteor_place.y);
    let head = start + u.meteor_place.zw * u.meteor_travel;
    let end = head - u.meteor_place.zw * u.meteor_tail;
    let lo = min(head, end) - 0.03;
    let hi = max(head, end) + 0.03;
    let k = band_corner(i);
    let p = vec2<f32>(select(lo.x, hi.x, (k & 1u) == 1u), select(lo.y, hi.y, (k >> 1u) == 1u));
    var out: VsOut;
    out.uv = vec2<f32>(p.x / aspect + 0.5, 1.0 - p.y);
    out.pos = vec4<f32>(out.uv.x * 2.0 - 1.0, p.y * 2.0 - 1.0, 0.0, 1.0);
    return out;
}

// Whether the land or the lake is in front of the sky at screen position `p`.
fn land_hides(uv: vec2<f32>, p: vec2<f32>, px: f32) -> bool {
    let dims = textureDimensions(land_cols);
    let last = i32(dims.x) - 1;
    let x = clamp(i32(uv.x * f32(dims.x)), 0, last);
    var tops = land_tops_at(x, false);
    if (u.near_fade > 0.0) {
        tops.z = max(tops.z, land_tops_at(x, true).z);
    }
    return p.y < max(max(tops.x, tops.y), tops.z) + px || (u.horizon == 4u && p.y < WATER);
}

// The light to lay over the picture, encoded; black where the land hides it.
fn meteor_pixel(uv: vec2<f32>) -> vec3<f32> {
    let p = screen_pos(uv);
    let dims = textureDimensions(land_cols);
    let px = (u.res.x / u.res.y) / f32(dims.x);
    if (land_hides(uv, p, px)) {
        return vec3<f32>(0.0);
    }
    return encode(meteor_light(p, px));
}

@fragment
fn fs_meteor(in: VsOut) -> @location(0) vec4<f32> {
    return vec4<f32>(meteor_pixel(in.uv), 1.0);
}

@fragment
fn fs_meteor_srgb(in: VsOut) -> @location(0) vec4<f32> {
    return vec4<f32>(pow(meteor_pixel(in.uv), vec3<f32>(2.2)), 1.0);
}

// ---- the moon --------------------------------------------------------
//
// Its own small draw over the finished picture, like the shooting star, and
// only while it shows. It hangs at a fixed place in the sky, so it drifts with
// the stars (see sky_pos). The disc is laid over the picture, so its dark side
// hides the stars and the aurora behind it as the real moon does; the halo is
// light, added to what is there. (The output is premultiplied: the colour is
// the light to add and the alpha how much of the picture the disc hides.)
// The unlit side hides only half, so the aurora, which lies in front of the
// moon, shows through it.

// The quad reaches this many radii from the centre: far enough for the halo
// to have faded away.
const MOON_REACH: f32 = 9.0;
// How bright the lit face is, as light before the tone map. (`encode`
// squeezes the top of the range: anything much above 1 reads as flat white and
// the face loses its texture, so it sits well below that.)
const MOON_LIGHT: f32 = 0.75;

// Where the moon's centre is on the screen, in screen heights, and its
// radius: the inverse of sky_pos.
fn moon_zoom() -> f32 {
    return 1.0 - 0.04 * u.camera.y;
}

// Where a place fixed in the sky (x as a fraction of the width, y in screen
// heights) is on the screen: the inverse of sky_pos.
fn sky_to_screen(place: vec2<f32>) -> vec2<f32> {
    let aspect = u.res.x / u.res.y;
    let s = vec2<f32>(place.x * aspect, place.y);
    return vec2<f32>((s.x - u.camera.x) / moon_zoom(), (s.y - u.camera.y * 0.3) / moon_zoom());
}

fn moon_center() -> vec2<f32> {
    return sky_to_screen(u.moon_place.xy);
}

fn moon_radius() -> f32 {
    return u.moon_place.z / moon_zoom();
}

@vertex
fn vs_moon(@builtin(vertex_index) i: u32) -> VsOut {
    let aspect = u.res.x / u.res.y;
    let reach = moon_radius() * MOON_REACH;
    let k = band_corner(i);
    let p = moon_center()
        + vec2<f32>(select(-reach, reach, (k & 1u) == 1u), select(-reach, reach, (k >> 1u) == 1u));
    var out: VsOut;
    out.uv = vec2<f32>(p.x / aspect + 0.5, 1.0 - p.y);
    out.pos = vec4<f32>(out.uv.x * 2.0 - 1.0, p.y * 2.0 - 1.0, 0.0, 1.0);
    return out;
}

// How much of the face a dark sea covers at `d`, the position on the disc in
// radii from its centre (x right, y up), as the northern hemisphere sees it.
fn moon_sea(d: vec2<f32>) -> f32 {
    var dark = 0.0;
    dark += exp(-dot(d - vec2<f32>(-0.28, 0.36), d - vec2<f32>(-0.28, 0.36)) / 0.09);
    dark += exp(-dot(d - vec2<f32>(0.10, 0.40), d - vec2<f32>(0.10, 0.40)) / 0.025);
    dark += exp(-dot(d - vec2<f32>(0.30, 0.14), d - vec2<f32>(0.30, 0.14)) / 0.035);
    dark += exp(-dot(d - vec2<f32>(0.52, -0.10), d - vec2<f32>(0.52, -0.10)) / 0.02);
    dark += exp(-dot(d - vec2<f32>(-0.55, 0.05), d - vec2<f32>(-0.55, 0.05)) / 0.08);
    dark += exp(-dot(d - vec2<f32>(-0.28, -0.36), d - vec2<f32>(-0.28, -0.36)) / 0.04);
    return min(dark, 1.0);
}

// The face's grain: bright highlands and a scatter of craters, as a factor
// near 1 for the albedo. `d` is the position on the disc in radii. The
// craters are one per cell of a grid 0.4 radii across, each with a darker
// floor and a brighter rim, and are big enough to show at 3 px or more.
fn moon_grain(d: vec2<f32>) -> f32 {
    let mottle = fbm(d * 2.4 + vec2<f32>(5.3, 1.7), 4, 83u);
    var grain = 0.72 + 0.56 * mottle;
    let cell = vec2<i32>(floor(d * 2.5));
    for (var dy = -1; dy <= 1; dy++) {
        for (var dx = -1; dx <= 1; dx++) {
            let c = cell + vec2<i32>(dx, dy);
            if (hash2(c, 91u) < 0.65) {
                let at = (vec2<f32>(c) + 0.2 + 0.6 * vec2<f32>(hash2(c, 93u), hash2(c, 95u))) * 0.4;
                let r = 0.07 + 0.09 * hash2(c, 97u);
                let k = length(d - at) / r;
                grain -= 0.22 * (1.0 - smoothstep(0.55, 0.95, k));
                grain += 0.20 * smoothstep(0.7, 1.0, k) * (1.0 - smoothstep(1.0, 1.35, k));
            }
        }
    }
    return grain;
}

// The picture's light and, in w, how much of the picture the moon hides.
fn moon_pixel(uv: vec2<f32>) -> vec4<f32> {
    let p = screen_pos(uv);
    let dims = textureDimensions(land_cols);
    let px = (u.res.x / u.res.y) / f32(dims.x);
    if (land_hides(uv, p, px)) {
        return vec4<f32>(0.0);
    }
    let radius = moon_radius();
    let d = (p - moon_center()) / radius;
    let dist = length(d);
    let cover = clamp((1.0 - dist) * radius / px + 0.5, 0.0, 1.0);

    // Which way the sun lights it: from the right while it waxes.
    let angle = 6.2831853 * u.moon_place.w;
    let sun = vec3<f32>(sin(angle), 0.0, -cos(angle));
    let face = vec3<f32>(d, sqrt(max(1.0 - dist * dist, 0.0)));
    let lit = smoothstep(-0.02, 0.10, dot(face, sun));
    let share = 0.5 - 0.5 * cos(angle);

    var light = vec3<f32>(0.0);
    // The halo, brighter the fuller the moon, gone by the quad's edge.
    let beyond = max(dist - 1.0, 0.0);
    let fade = 1.0 - smoothstep(0.0, MOON_REACH, dist);
    let halo = share * (0.09 * exp(-1.8 * beyond) + 0.012) * fade * fade;
    // (It lies over the dark side of the disc too, so that side does not
    // stand out as a hole in the glow.)
    light += vec3<f32>(0.70, 0.80, 1.0) * u.moon_look.xyz * halo;
    // A ring of thin cloud round it: red inside, blue outside, as ice halos are.
    if (u.moon_look.w > 0.0) {
        let across = (dist - 5.2) / 0.32;
        let band = exp(-across * across) * u.moon_look.w * fade;
        let spectrum = mix(vec3<f32>(1.0, 0.55, 0.45), vec3<f32>(0.5, 0.7, 1.0), smoothstep(-1.0, 1.0, across));
        light += spectrum * (0.1 * band * (0.4 + 0.6 * share));
    }
    // The disc: pale, with dark seas, its unlit part only faintly there.
    // Dark seas, the grain of highlands and craters, and a little darkening
    // toward the edge so the disc reads as a ball.
    let limb = 0.8 + 0.2 * sqrt(max(1.0 - dist * dist, 0.0));
    let albedo = (1.0 - 0.45 * moon_sea(d)) * moon_grain(d) * limb;
    let face_light = vec3<f32>(1.0, 0.96, 0.88) * u.moon_look.xyz * (MOON_LIGHT * albedo * lit)
        + vec3<f32>(0.008, 0.012, 0.028) * (1.0 - lit);
    // The aurora lies in front of the moon, so the unlit side only half hides
    // what is behind it (it still dims the stars there); the lit side hides
    // all of it.
    let hides = cover * mix(0.5, 1.0, lit);
    light += face_light * hides;
    return vec4<f32>(encode(light), hides);
}

@fragment
fn fs_moon(in: VsOut) -> @location(0) vec4<f32> {
    return moon_pixel(in.uv);
}

@fragment
fn fs_moon_srgb(in: VsOut) -> @location(0) vec4<f32> {
    let m = moon_pixel(in.uv);
    return vec4<f32>(pow(m.rgb, vec3<f32>(2.2)), m.a);
}

// ---- planets -----------------------------------------------------------
//
// Two steady points of light among the stars, fixed in the sky like the moon.
// Each is a small quad over the finished picture, at the target's own
// resolution (the stars are drawn at a third of it, so a planet is a little
// crisper and brighter than any star) and added as light, behind the land.

const PLANET_REACH_PX: f32 = 14.0;

struct PlanetOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) which: u32,
};

fn planet_data(which: u32) -> vec4<f32> {
    if (which == 0u) {
        return u.planet_a;
    }
    if (which == 1u) {
        return u.planet_b;
    }
    return u.planet_c;   // the satellite, drawn as one more point
}

@vertex
fn vs_planet(@builtin(vertex_index) i: u32) -> PlanetOut {
    let aspect = u.res.x / u.res.y;
    let which = i / 6u;
    let data = planet_data(which);
    let reach = PLANET_REACH_PX * u.target_px * select(0.0, 1.0, data.w > 0.5);
    let k = band_corner(i % 6u);
    let p = sky_to_screen(data.xy)
        + vec2<f32>(select(-reach, reach, (k & 1u) == 1u), select(-reach, reach, (k >> 1u) == 1u));
    var out: PlanetOut;
    out.uv = vec2<f32>(p.x / aspect + 0.5, 1.0 - p.y);
    out.pos = vec4<f32>(out.uv.x * 2.0 - 1.0, p.y * 2.0 - 1.0, 0.0, 1.0);
    out.which = which;
    return out;
}

fn planet_tint(kind: f32) -> vec3<f32> {
    if (kind < 1.5) {
        return vec3<f32>(1.0, 0.96, 0.88);   // Venus: white with a little warmth
    }
    if (kind < 2.5) {
        return vec3<f32>(1.0, 0.93, 0.80);   // Jupiter: cream
    }
    if (kind < 3.5) {
        return vec3<f32>(1.0, 0.58, 0.40);   // Mars: rust
    }
    if (kind < 4.5) {
        return vec3<f32>(0.96, 0.88, 0.66);  // Saturn: pale gold
    }
    return vec3<f32>(0.95, 0.97, 1.0);       // a satellite: steady cool white
}

fn planet_light(in: PlanetOut) -> vec3<f32> {
    let p = screen_pos(in.uv);
    let dims = textureDimensions(land_cols);
    let px = (u.res.x / u.res.y) / f32(dims.x);
    if (land_hides(in.uv, p, px)) {
        return vec3<f32>(0.0);
    }
    let data = planet_data(in.which);
    // Its distance from the middle, in target pixels.
    let d = length(p - sky_to_screen(data.xy)) / u.target_px;
    // (A satellite is a little smaller and has hardly any glow.)
    let small = data.w > 4.5;
    let sigma = select(1.3, 1.0, small);
    let core = exp(-d * d / (2.0 * sigma * sigma));
    // (A faint, tight glow: the encoding stretches small light, so a long tail
    // would show as a disc.)
    let halo = select(0.02, 0.006, small) * exp(-d * d / (2.0 * 3.5 * 3.5));
    return encode(planet_tint(data.w) * (0.8 * data.z * (core + halo)));
}

@fragment
fn fs_planet(in: PlanetOut) -> @location(0) vec4<f32> {
    return vec4<f32>(planet_light(in), 1.0);
}

@fragment
fn fs_planet_srgb(in: PlanetOut) -> @location(0) vec4<f32> {
    return vec4<f32>(pow(planet_light(in), vec3<f32>(2.2)), 1.0);
}

// ---- the Star of Bethlehem -------------------------------------------------
//
// One bright golden star, long-rayed (a vertical beam longer than the cross
// arm), at a fixed place in the sky like the moon, kept clear of the moon.
// Drawn as light behind the land at the target's resolution.

const STAR_REACH_X: f32 = 60.0;    // the quad's half-size, in target pixels
const STAR_REACH_Y: f32 = 130.0;

// Where the star is on the screen: its own place, or the mirrored one if the
// moon is near.
fn star_center() -> vec2<f32> {
    let a = sky_to_screen(vec2<f32>(0.34, 0.66));
    let b = sky_to_screen(vec2<f32>(0.66, 0.66));
    if (u.moon_place.z > 0.0 && length(moon_center() - a) < 0.2) {
        return b;
    }
    return a;
}

struct StarOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_star(@builtin(vertex_index) i: u32) -> StarOut {
    let aspect = u.res.x / u.res.y;
    let k = band_corner(i);
    let reach = vec2<f32>(STAR_REACH_X, STAR_REACH_Y) * u.target_px;
    let p = star_center()
        + vec2<f32>(select(-reach.x, reach.x, (k & 1u) == 1u), select(-reach.y, reach.y, (k >> 1u) == 1u));
    var out: StarOut;
    out.uv = vec2<f32>(p.x / aspect + 0.5, 1.0 - p.y);
    out.pos = vec4<f32>(out.uv.x * 2.0 - 1.0, p.y * 2.0 - 1.0, 0.0, 1.0);
    return out;
}

fn star_light(in: StarOut) -> vec3<f32> {
    let p = screen_pos(in.uv);
    let dims = textureDimensions(land_cols);
    let px = (u.res.x / u.res.y) / f32(dims.x);
    if (land_hides(in.uv, p, px)) {
        return vec3<f32>(0.0);
    }
    // Its distance from the middle, in target pixels (y up on the screen).
    let d = (p - star_center()) / u.target_px;
    let s = clamp(u.bethlehem, 0.0, 1.0);
    let twinkle = 0.92 + 0.08 * sin(u.time * 1.3) * sin(u.time * 0.37 + 1.0);
    let r2 = dot(d, d);
    let core = exp(-r2 / (2.0 * 2.2 * 2.2));
    let halo = 0.07 * exp(-r2 / (2.0 * 9.0 * 9.0));
    // Rays: the upright pair a little longer than the diagonal pair, all thin
    // and getting longer as the star brightens.
    let up = exp(-abs(d.x) / 1.0) * exp(-abs(d.y) / (9.0 + 15.0 * s))
        + exp(-abs(d.y) / 1.0) * exp(-abs(d.x) / (7.0 + 11.0 * s));
    let diag = vec2<f32>(d.x + d.y, d.x - d.y) * 0.70710678;
    let slant = exp(-abs(diag.x) / 0.9) * exp(-abs(diag.y) / (4.0 + 7.0 * s))
        + exp(-abs(diag.y) / 0.9) * exp(-abs(diag.x) / (4.0 + 7.0 * s));
    // A faint tail trails below, like the old pictures of it.
    let tail = 0.2 * exp(-abs(d.x) / (1.6 + 0.04 * max(-d.y, 0.0))) * exp(-max(-d.y, 0.0) / (30.0 + 30.0 * s)) * step(d.y, 0.0)
        * (1.0 - smoothstep(80.0, 128.0, -d.y));
    let light = (1.2 * core + halo + 0.5 * up + 0.28 * slant + tail) * (0.35 + 0.65 * s) * twinkle;
    return encode(vec3<f32>(1.0, 0.88, 0.55) * light);
}

@fragment
fn fs_star(in: StarOut) -> @location(0) vec4<f32> {
    return vec4<f32>(star_light(in), 1.0);
}

@fragment
fn fs_star_srgb(in: StarOut) -> @location(0) vec4<f32> {
    return vec4<f32>(pow(star_light(in), vec3<f32>(2.2)), 1.0);
}

// ---- the Milky Way -----------------------------------------------------
//
// A broad, faint band laid over the sky in the reduced-resolution texture
// (after the aurora, before the land covers it), as light: a soft tilted
// ridge, brighter along one stretch, mottled by noise with a darker dust lane
// down its middle and a sprinkle of faint stars in it. It lives in the sky's
// own coordinates, so it drifts with the stars, and u.milky_a.w (its strength)
// carries the moon's dimming.

// (The output gamma stretches a faint tail: this looks about twice as wide.)
const MILKY_WIDTH: f32 = 0.12;
// The narrower, brighter body inside it.
const MILKY_BODY: f32 = 0.05;

@fragment
fn fs_milky(in: VsOut) -> @location(0) vec4<f32> {
    let p = screen_pos(in.uv);
    let sky = sky_pos(p);
    let s = sky - vec2<f32>(0.0, 0.62);
    let dir = u.milky_a.xy;
    let across = dot(s, vec2<f32>(-dir.y, dir.x)) - u.milky_a.z;
    let along = dot(s, dir) - u.milky_b.x;
    // Outside the band there is nothing to work out.
    // A broad faint wash around a narrower, brighter body, so it reads as a
    // band with edges and not as a smudge.
    let band = 0.35 * exp(-across * across / (2.0 * MILKY_WIDTH * MILKY_WIDTH))
        + 0.65 * exp(-across * across / (2.0 * MILKY_BODY * MILKY_BODY));
    // Dim toward the horizon, where the haze is.
    let high = smoothstep(0.08, 0.5, p.y);
    if (band * high < 0.004) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let core = 0.45 + 0.55 * exp(-along * along / (2.0 * 0.45 * 0.45));
    // Fine grain in the light, stretched along the band so it looks like
    // streaks of dust and not round blotches; and a thin dark lane that
    // wanders down the middle.
    let q_band = vec2<f32>(along * 4.0, across * 14.0);
    let cloud = fbm(q_band + vec2<f32>(3.1, 7.7), 3, 61u);
    let lane_at = 0.02 * (fbm(vec2<f32>(along * 3.0, 0.5), 2, 67u) - 0.5) * 4.0;
    let lane = 1.0 - 0.45 * exp(-(across - lane_at) * (across - lane_at) / (2.0 * 0.018 * 0.018));
    let density = band * high * core * lane * (0.8 + 0.5 * cloud);
    var light = mix(vec3<f32>(0.55, 0.62, 0.85), vec3<f32>(0.95, 0.85, 0.72), core * core) * (0.0022 * density);
    // Faint stars, like the sky's own: a soft point at a jittered place in a
    // cell of the sky (4 texels across, the point at least a texel inside
    // it), so one drifting across a texel boundary fades from one texel to
    // the next and does not hop.
    // Whether a cell has one is decided once, at the cell's centre (a gate
    // that varied across the cell would cut a star off as the sky drifted).
    let q = sky * (u.res.y / 4.0);
    let cell = vec2<i32>(floor(q));
    let centre = (vec2<f32>(cell) + 0.5) * (4.0 / u.res.y) - vec2<f32>(0.0, 0.62);
    let across_c = dot(centre, vec2<f32>(-dir.y, dir.x)) - u.milky_a.z;
    let along_c = dot(centre, dir) - u.milky_b.x;
    let crowd = exp(-across_c * across_c / (2.0 * MILKY_WIDTH * MILKY_WIDTH))
        * smoothstep(0.08, 0.5, centre.y + 0.62)
        * (0.45 + 0.55 * exp(-along_c * along_c / (2.0 * 0.45 * 0.45)));
    if (crowd > 0.02 && hash2(cell, 71u) < 0.5 * crowd) {
        let jitter = vec2<f32>(hash2(cell, 75u), hash2(cell, 77u)) * 0.5 + 0.25;
        let offs = (fract(q) - jitter) * 4.0;   // in texels
        // Many dim ones and a few bright.
        let mag = hash2(cell, 73u);
        let shine = exp(-dot(offs, offs) / 0.6) * (0.003 + 0.01 * mag * mag * mag);
        light += vec3<f32>(0.9, 0.92, 1.0) * shine;
    }
    // The same dither as the sky's, so the broad faint glow does not band.
    let dither = (hash2(vec2<i32>(in.pos.xy), 9001u) - 0.5) / 255.0;
    return vec4<f32>(max(encode(light * u.milky_a.w) + dither, vec3<f32>(0.0)), 1.0);
}

// ---- geese -----------------------------------------------------------
//
// A flock crossing the sky now and then, scheduled on the CPU (see
// src/wildlife.rs). Each goose is its own small quad over the finished
// picture, dark and solid like the bats; they show mostly against the aurora
// and the moon's glow. The leader flies at the front of a V.

struct GooseOut {
    @builtin(position) pos: vec4<f32>,
    // Where the pixel is from the goose's middle, in half wingspans, y up.
    @location(0) at: vec2<f32>,
    // One target pixel in half wingspans, where its wings are in their beat
    // (-1 down .. 1 up), and how much of it is there.
    @location(1) @interpolate(flat) look: vec3<f32>,
    // The sleigh's parts only: which one (0 a reindeer, 1 the leader with the
    // red nose, 2 the sleigh) and where its stride is (0..1).
    @location(2) @interpolate(flat) part: vec2<f32>,
};

@vertex
fn vs_goose(@builtin(vertex_index) i: u32) -> GooseOut {
    if (u.flock_more.w > 0.5) {
        return sleigh_vertex(i);
    }
    let n = i / 6u;
    let aspect = u.res.x / u.res.y;
    let dir = u.flock_place.y;
    let wingspan = u.flock_place.w;
    // The leader's place; it enters and leaves well beyond the screen's edges
    // so that the whole V is out of sight at either end of its crossing.
    let lead = vec2<f32>(dir * (u.flock_place.z - 0.5) * (aspect + 0.25), u.flock_place.x);
    // The rest trail back in two lines, each goose a little out of true.
    let rank = f32((n + 1u) / 2u);
    let side = select(1.0, -1.0, (n & 1u) == 1u) * select(0.0, 1.0, n > 0u);
    let jitter = vec2<f32>(hash2(vec2<i32>(i32(n), 1), 7001u), hash2(vec2<i32>(i32(n), 2), 7001u)) - 0.5;
    let centre = lead
        + vec2<f32>(-dir * rank * 1.5 * wingspan, side * rank * 0.9 * wingspan)
        + jitter * 0.5 * wingspan;
    // (An owl beats its wings in bursts, three times in its crossing, and
    // glides between.)
    let rests = select(1.0, smoothstep(-0.2, 0.5, sin(6.2831853 * 3.0 * u.flock_place.z)), u.flock_more.z > 0.5);
    let beat = rests * sin(6.2831853 * (u.flock_more.y + 0.12 * hash2(vec2<i32>(i32(n), 3), 7001u)));
    let half = max(0.5 * wingspan, 2.0 * u.target_px);

    let k = band_corner(i % 6u);
    let corner = vec2<f32>(f32(k & 1u), f32(k >> 1u)) * 2.0 - 1.0;
    var out: GooseOut;
    out.part = vec2<f32>(0.0);
    out.at = corner * vec2<f32>(1.15, 0.9);
    out.look = vec3<f32>(u.target_px / half, beat, 1.0);
    let p = centre + out.at * half;
    out.pos = vec4<f32>(p.x / aspect * 2.0, p.y * 2.0 - 1.0, 0.0, 1.0);
    return out;
}

// ---- Father Christmas's sleigh -----------------------------------------
//
// The same flock draw, as seven quads in a line (u.flock_more.w is 1): quad 0
// is the sleigh, the rest are six reindeer in three pairs ahead of it, the
// first with a glowing red nose. The reindeer are the ground deer's
// silhouette at a bounding stride. `flock_place.w` is a reindeer's half size;
// everything else is in multiples of it. The whole team crosses with the
// leader entering and the sleigh's sparkling trail leaving beyond the
// screen's edges.

fn sleigh_vertex(i: u32) -> GooseOut {
    let n = i / 6u;
    let aspect = u.res.x / u.res.y;
    let dir = u.flock_place.y;
    let size = u.flock_place.w;
    // The leader's place. The team and trail reach about 14 sizes behind it.
    let reach = 15.0 * size;
    let lead = vec2<f32>(
        dir * mix(-(0.5 * aspect + 0.05), 0.5 * aspect + reach + 0.05, u.flock_place.z),
        u.flock_place.x);
    let stride = u.flock_more.y;
    var centre = lead;
    var half = max(size, 2.0 * u.target_px);
    var kind = 0.0;
    var phase = fract(stride);
    var span = vec2<f32>(-1.3, 1.3);
    if (n == 0u) {
        // The sleigh behind the three pairs, riding a little low.
        half = max(1.7 * size, 2.0 * u.target_px);
        centre = lead + vec2<f32>(-dir * 7.3 * size, -0.2 * size + 0.12 * size * sin(6.2831853 * stride));
        kind = 2.0;
        // (Its sparkling trail runs far behind it, to the left for heading right.)
        span = vec2<f32>(-3.6, 1.5);
    } else {
        let k = n - 1u;
        let col = f32(k / 2u);
        let row = f32(k & 1u);
        phase = fract(stride + 0.13 * col + 0.07 * row);
        // The second of each pair is a little ahead and higher (it is further
        // off). Each bounds on its own beat.
        let bound = 0.3 * size * sin(6.2831853 * fract(stride + 0.3 * col + 0.5 * row));
        centre = lead + vec2<f32>(dir * (0.4 * row - 2.1 * col) * size, (0.15 * row + 0.2 * (1.0 - col) * 0.0) * size + bound);
        kind = select(0.0, 1.0, n == 1u);
    }
    let k = band_corner(i % 6u);
    let corner = vec2<f32>(f32(k & 1u), f32(k >> 1u)) * 2.0 - 1.0;
    var out: GooseOut;
    // `at` is where the pixel is from the quad's middle in half sizes, y up
    // (x already turned the way it is going, for the pixel stage to undo).
    out.at = vec2<f32>(dir * mix(span.x, span.y, 0.5 * (corner.x + 1.0)), corner.y * 0.95);
    out.look = vec3<f32>(u.target_px / half, 0.0, 1.0);
    out.part = vec2<f32>(kind, phase);
    let p = centre + out.at * half;
    out.pos = vec4<f32>(p.x / aspect * 2.0, p.y * 2.0 - 1.0, 0.0, 1.0);
    return out;
}

fn cover_of(d: f32, px: f32) -> f32 {
    return 1.0 - smoothstep(-px, px, d);
}

// The sleigh: runners, a curled body, Santa and his sack, in the sleigh's
// half lengths with the front to the right. Returns the dark parts' coverage
// in x, the sack's in y, the red coat and hat's in z and the white trim's in w.
fn sleigh_cover(q: vec2<f32>, px: f32) -> vec4<f32> {
    var d = sd_capsule(q, vec2<f32>(-0.62, -0.14), vec2<f32>(0.62, -0.14), 0.2);
    d = min(d, sd_capsule(q, vec2<f32>(0.74, -0.05), vec2<f32>(0.98, 0.28), 0.07));
    d = min(d, sd_capsule(q, vec2<f32>(-0.74, -0.05), vec2<f32>(-0.82, 0.14), 0.07));
    d = min(d, sd_capsule(q, vec2<f32>(-0.82, -0.62), vec2<f32>(0.78, -0.62), 0.045));
    d = min(d, sd_capsule(q, vec2<f32>(0.78, -0.62), vec2<f32>(1.0, -0.40), 0.045));
    d = min(d, sd_capsule(q, vec2<f32>(-0.82, -0.62), vec2<f32>(-0.9, -0.46), 0.045));
    d = min(d, sd_capsule(q, vec2<f32>(-0.45, -0.62), vec2<f32>(-0.45, -0.3), 0.035));
    d = min(d, sd_capsule(q, vec2<f32>(0.4, -0.62), vec2<f32>(0.4, -0.3), 0.035));
    let sack = sd_ellipse(q, vec2<f32>(-0.55, 0.16), vec2<f32>(0.24, 0.28));
    let coat = min(
        sd_ellipse(q, vec2<f32>(-0.02, 0.2), vec2<f32>(0.26, 0.3)),
        sd_capsule(q, vec2<f32>(-0.04, 0.62), vec2<f32>(-0.36, 0.5), 0.1));
    let head = length(q - vec2<f32>(0.0, 0.54)) - 0.11;
    let trim = min(
        length(q - vec2<f32>(-0.42, 0.48)) - 0.065,
        sd_capsule(q, vec2<f32>(0.1, 0.5), vec2<f32>(0.07, 0.4), 0.06));
    return vec4<f32>(cover_of(d, px), cover_of(sack, px), cover_of(min(coat, head), px), cover_of(trim, px));
}

// Sparkling dust behind the sleigh, in its half lengths: gold points that
// twinkle and thin out with distance. Light (it adds, covering nothing).
fn sleigh_dust(q: vec2<f32>, time: f32) -> f32 {
    let s = -q.x - 0.9;
    if (s <= 0.0) {
        return 0.0;
    }
    let cell = i32(floor(s / 0.2));
    var light = 0.0;
    for (var k = -1; k <= 1; k++) {
        let id = cell + k;
        if (id < 0) {
            continue;
        }
        let h1 = hash2(vec2<i32>(id, 5), 7101u);
        let h2 = hash2(vec2<i32>(id, 6), 7101u);
        let along = (f32(id) + h1) * 0.2;
        let at = vec2<f32>(-(0.9 + along), -0.4 + (h2 - 0.5) * 0.5);
        let away = q - at;
        let twinkle = 0.5 + 0.5 * sin(6.2831853 * (3.0 * time + 7.0 * h1));
        // Thinner with distance, and gone before the quad's far end so that
        // no edge shows.
        let fade = exp(-along / 1.6) * (1.0 - smoothstep(1.9, 2.5, along));
        light += twinkle * fade * (exp(-dot(away, away) / 0.005) + 0.3 * exp(-dot(away, away) / 0.012));
    }
    return light;
}

fn sleigh_pixel(in: GooseOut, srgb: bool) -> vec4<f32> {
    let px = in.look.x;
    let dir = u.flock_place.y;
    let q = vec2<f32>(in.at.x * dir, in.at.y);
    let dark = vec3<f32>(0.02, 0.025, 0.04);
    var col = dark;
    var cover = 0.0;
    var glow = vec3<f32>(0.0);
    if (in.part.x > 1.5) {
        let c = sleigh_cover(q, px);
        col = mix(col, vec3<f32>(0.14, 0.08, 0.05), c.y);
        col = mix(col, vec3<f32>(0.5, 0.04, 0.05), c.z);
        col = mix(col, vec3<f32>(0.85, 0.85, 0.9), c.w);
        cover = max(max(c.x, c.y), max(c.z, c.w));
        // The lantern on the sleigh's prow, and the dust.
        let lamp = q - vec2<f32>(1.02, 0.36);
        glow += vec3<f32>(1.0, 0.72, 0.3) * (0.8 * exp(-dot(lamp, lamp) / 0.012));
        glow += vec3<f32>(1.0, 0.84, 0.45) * (0.9 * sleigh_dust(q, in.part.y));
    } else {
        // A reindeer is the ground deer at a bound: its feet at the bottom of
        // the quad, scaled to fit it.
        let qd = vec2<f32>(q.x, q.y) * 0.65 + vec2<f32>(0.1, 0.6);
        cover = cover_of(deer_sd(qd, in.part.y), px * 0.65);
        if (in.part.x > 0.5) {
            // The leader's nose: a red point with a glow around it.
            let nose = qd - vec2<f32>(0.625, 0.855);
            let core = cover_of(length(nose) - 0.04, px * 0.65);
            col = mix(col, vec3<f32>(1.0, 0.1, 0.05), core);
            cover = max(cover, core);
            glow += vec3<f32>(1.0, 0.08, 0.04) * (0.9 * exp(-dot(nose, nose) / 0.012));
        }
    }
    cover = cover * 0.94 * in.look.z;
    if (srgb) {
        col = pow(col, vec3<f32>(2.2));
        glow = pow(glow, vec3<f32>(2.2));
    }
    // Premultiplied: the solid parts cover what is behind, the glow adds.
    return vec4<f32>(col * cover + glow, cover);
}

// An owl: broad rounded wings, a round head toward where it is going and a
// short tail.
fn owl_pixel(in: GooseOut, srgb: bool) -> vec4<f32> {
    let px = in.look.x;
    let heading = u.flock_place.y;
    let x = abs(in.at.x);
    let arm = (0.05 + 0.5 * in.look.y) * x - 0.15 * x * x;
    let thick = 0.11 * sqrt(clamp(1.0 - 0.85 * x * x, 0.0, 1.0)) + 0.02;
    let wing = (1.0 - smoothstep(-px, px, abs(in.at.y - arm) - thick))
        * (1.0 - smoothstep(-px, px, x - 1.0));
    let q = vec2<f32>(in.at.x * heading, in.at.y);
    let body = 1.0 - smoothstep(-px, px, (length(q / vec2<f32>(0.26, 0.16)) - 1.0) * 0.16);
    let head = 1.0 - smoothstep(-px, px, length(q - vec2<f32>(0.3, 0.04)) - 0.15);
    let tail = 1.0 - smoothstep(-px, px, (length((q - vec2<f32>(-0.38, 0.0)) / vec2<f32>(0.2, 0.09)) - 1.0) * 0.09);
    var c = vec3<f32>(0.02, 0.025, 0.04);
    if (srgb) {
        c = pow(c, vec3<f32>(2.2));
    }
    let cover = max(max(wing, body), max(head, tail)) * 0.92 * in.look.z;
    return vec4<f32>(c * cover, cover);
}

// A dark body and two arched wings that lift and fall.
fn goose_pixel(in: GooseOut, srgb: bool) -> vec4<f32> {
    if (u.flock_more.w > 0.5) {
        return sleigh_pixel(in, srgb);
    }
    if (u.flock_more.z > 0.5) {
        return owl_pixel(in, srgb);
    }
    let px = in.look.x;
    let x = abs(in.at.x);
    let arm = (0.12 + 0.95 * in.look.y) * x - 0.25 * x * x;
    let thick = 0.05 + 0.1 * (1.0 - x);
    let wing = (1.0 - smoothstep(-px, px, abs(in.at.y - arm) - thick))
        * (1.0 - smoothstep(-px, px, x - 1.0));
    let body = 1.0 - smoothstep(-px, px, (length(in.at / vec2<f32>(0.24, 0.12)) - 1.0) * 0.12);
    var c = vec3<f32>(0.02, 0.025, 0.04);
    if (srgb) {
        c = pow(c, vec3<f32>(2.2));
    }
    let cover = max(wing, body) * 0.92 * in.look.z;
    return vec4<f32>(c * cover, cover);
}

@fragment
fn fs_goose(in: GooseOut) -> @location(0) vec4<f32> {
    return goose_pixel(in, false);
}

@fragment
fn fs_goose_srgb(in: GooseOut) -> @location(0) vec4<f32> {
    return goose_pixel(in, true);
}

// ---- a fox or a deer -------------------------------------------------
//
// One walker on the near ground, drawn over the finished picture as the
// pumpkins are: once for the stretch of ground the foreground holds and once
// for the one it is fading to. A fade takes it out on the old ground and in
// on the new, so it never slides, pops or shows twice. Its feet stand on
// near_ground at its place; the land's trees are behind it.

struct VisitorOut {
    @builtin(position) pos: vec4<f32>,
    // Where the pixel is from the animal's feet, in its heights, facing +x.
    @location(0) at: vec2<f32>,
    // One target pixel in its heights, its stride, and how much of it is there.
    @location(1) @interpolate(flat) look: vec3<f32>,
    // The pixel's screen position, and how far the ground it stands on is
    // shifted (see land_x).
    @location(2) where_: vec2<f32>,
    @location(3) @interpolate(flat) offset: f32,
};

@vertex
fn vs_visitor(@builtin(vertex_index) i: u32) -> VisitorOut {
    let aspect = u.res.x / u.res.y;
    let going = i >= 6u;
    let offset = select(u.near_from, u.near_to, going);
    // It dissolves out on the old ground in the first half of a fade and in on
    // the new one in the second, so that there are never two of it.
    let weight = clamp(select(1.0 - 2.0 * u.near_fade, 2.0 * u.near_fade - 1.0, going), 0.0, 1.0);
    let size = u.visitor_place.w;
    let dir = u.visitor_place.z;
    let across = u.visitor_place.y * aspect;
    // (Sunk a little, so that it never floats on a slope.)
    let feet = max(near_ground(across + offset) - 0.05 * size, 0.0);
    let solid = select(0.0, weight, u.visitor_place.x > 0.0);

    let k = band_corner(i % 6u);
    let corner = vec2<f32>(f32(k & 1u), f32(k >> 1u));
    var out: VisitorOut;
    out.at = vec2<f32>(mix(-1.8, 1.8, corner.x), mix(-0.1, 1.4, corner.y)) * select(0.0, 1.0, solid > 0.0);
    out.look = vec3<f32>(u.target_px / size, u.visitor_more.x, solid);
    let p = vec2<f32>(across + out.at.x * size * dir, feet + out.at.y * size);
    out.where_ = p;
    out.offset = offset;
    out.pos = vec4<f32>(p.x / aspect * 2.0, p.y * 2.0 - 1.0, 0.0, 1.0);
    return out;
}

// The distance from `p` to the segment a..b, less its radius.
fn sd_capsule(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = clamp(dot(pa, ba) / dot(ba, ba), 0.0, 1.0);
    return length(pa - ba * h) - r;
}

// (Roughly) the distance from `p` to an ellipse of radii `r` at `c`.
fn sd_ellipse(p: vec2<f32>, c: vec2<f32>, r: vec2<f32>) -> f32 {
    return (length((p - c) / r) - 1.0) * min(r.x, r.y);
}

// A leg from a hip at height `hip` to a foot that swings and lifts as the
// stride goes round.
fn leg(p: vec2<f32>, x0: f32, hip: f32, phase: f32, stride: f32, reach: f32, radius: f32) -> f32 {
    let a = 6.2831853 * fract(stride + phase);
    let foot = vec2<f32>(x0 + reach * sin(a), 0.05 * max(cos(a), 0.0));
    return sd_capsule(p, vec2<f32>(x0, hip), foot, radius);
}

fn deer_sd(q: vec2<f32>, stride: f32) -> f32 {
    var d = sd_ellipse(q, vec2<f32>(0.0, 0.60), vec2<f32>(0.36, 0.145));
    d = min(d, sd_capsule(q, vec2<f32>(0.26, 0.64), vec2<f32>(0.44, 0.84), 0.055));
    d = min(d, sd_ellipse(q, vec2<f32>(0.52, 0.86), vec2<f32>(0.10, 0.047)));
    d = min(d, sd_capsule(q, vec2<f32>(0.46, 0.89), vec2<f32>(0.42, 0.95), 0.018));
    // Antlers: a beam sweeping back and up, with two tines.
    d = min(d, sd_capsule(q, vec2<f32>(0.47, 0.90), vec2<f32>(0.40, 1.08), 0.011));
    d = min(d, sd_capsule(q, vec2<f32>(0.43, 0.99), vec2<f32>(0.53, 1.05), 0.009));
    d = min(d, sd_capsule(q, vec2<f32>(0.40, 1.08), vec2<f32>(0.46, 1.18), 0.009));
    d = min(d, sd_capsule(q, vec2<f32>(0.40, 1.08), vec2<f32>(0.32, 1.15), 0.009));
    d = min(d, sd_capsule(q, vec2<f32>(-0.34, 0.66), vec2<f32>(-0.41, 0.72), 0.03));
    d = min(d, leg(q, -0.27, 0.56, 0.0, stride, 0.09, 0.032));
    d = min(d, leg(q, -0.19, 0.56, 0.5, stride, 0.09, 0.032));
    d = min(d, leg(q, 0.19, 0.56, 0.5, stride, 0.09, 0.032));
    d = min(d, leg(q, 0.27, 0.56, 0.0, stride, 0.09, 0.032));
    return d;
}

fn fox_sd(q: vec2<f32>, stride: f32) -> f32 {
    var d = sd_ellipse(q, vec2<f32>(0.0, 0.50), vec2<f32>(0.30, 0.13));
    d = min(d, sd_capsule(q, vec2<f32>(0.24, 0.52), vec2<f32>(0.38, 0.62), 0.085));
    d = min(d, sd_ellipse(q, vec2<f32>(0.42, 0.63), vec2<f32>(0.11, 0.085)));
    d = min(d, sd_capsule(q, vec2<f32>(0.49, 0.62), vec2<f32>(0.66, 0.57), 0.033));
    d = min(d, sd_capsule(q, vec2<f32>(0.38, 0.69), vec2<f32>(0.40, 0.90), 0.028));
    d = min(d, sd_capsule(q, vec2<f32>(0.46, 0.69), vec2<f32>(0.49, 0.88), 0.026));
    // The brush, trailing and a little low.
    let t = q - vec2<f32>(-0.58, 0.46);
    let tilt = vec2<f32>(0.9553 * t.x + 0.2955 * t.y, -0.2955 * t.x + 0.9553 * t.y);
    d = min(d, sd_ellipse(tilt, vec2<f32>(0.0), vec2<f32>(0.30, 0.085)));
    d = min(d, leg(q, -0.20, 0.42, 0.0, stride, 0.15, 0.026));
    d = min(d, leg(q, -0.12, 0.42, 0.5, stride, 0.15, 0.026));
    d = min(d, leg(q, 0.17, 0.42, 0.5, stride, 0.15, 0.026));
    d = min(d, leg(q, 0.25, 0.42, 0.0, stride, 0.15, 0.026));
    return d;
}

// A rabbit mid-hop: `hop` is the stride 0..1, and it is in the air for the
// first half of it.
fn rabbit_sd(q0: vec2<f32>, hop: f32) -> f32 {
    let air = max(sin(6.2831853 * hop), 0.0);
    // Up and a little forward at the top, the body stretched as it flies.
    let q = q0 - vec2<f32>(0.0, 0.22 * air);
    var d = sd_ellipse(q, vec2<f32>(0.0, 0.30), vec2<f32>(0.27 + 0.06 * air, 0.17));
    d = min(d, sd_ellipse(q, vec2<f32>(-0.12, 0.28), vec2<f32>(0.19, 0.21)));
    d = min(d, sd_ellipse(q, vec2<f32>(0.30, 0.43), vec2<f32>(0.115, 0.095)));
    // Ears, held up and a little back.
    d = min(d, sd_capsule(q, vec2<f32>(0.28, 0.50), vec2<f32>(0.21, 0.88), 0.032));
    d = min(d, sd_capsule(q, vec2<f32>(0.34, 0.50), vec2<f32>(0.36, 0.86), 0.030));
    // The scut, and the legs: the hind foot reaches back, the forefoot forward.
    d = min(d, length(q - vec2<f32>(-0.31, 0.36)) - 0.07);
    d = min(d, sd_capsule(q, vec2<f32>(-0.10, 0.12), vec2<f32>(-0.28 + 0.2 * air, 0.02), 0.045));
    d = min(d, sd_capsule(q, vec2<f32>(0.20, 0.20), vec2<f32>(0.30 + 0.06 * air, 0.0), 0.03));
    return d;
}

fn turkey_sd(q: vec2<f32>, stride: f32) -> f32 {
    var d = sd_ellipse(q, vec2<f32>(0.0, 0.46), vec2<f32>(0.28, 0.2));
    // The fan: a half disc of tail feathers standing up behind.
    let f = q - vec2<f32>(-0.20, 0.58);
    let fan = max(length(f) - 0.40, -f.y * 0.9 - 0.0) ;
    d = min(d, fan);
    d = min(d, sd_capsule(q, vec2<f32>(0.20, 0.55), vec2<f32>(0.34, 0.84), 0.05));
    d = min(d, length(q - vec2<f32>(0.36, 0.88)) - 0.075);
    d = min(d, sd_capsule(q, vec2<f32>(0.42, 0.87), vec2<f32>(0.50, 0.85), 0.018));
    d = min(d, leg(q, -0.04, 0.34, 0.0, stride, 0.08, 0.022));
    d = min(d, leg(q, 0.08, 0.34, 0.5, stride, 0.08, 0.022));
    return d;
}

fn visitor_pixel(in: VisitorOut, srgb: bool) -> vec4<f32> {
    let px = in.look.x;
    let stride = in.look.y;
    let kind = u.visitor_place.x;
    var d = fox_sd(in.at, stride);
    if (kind > 3.5) {
        d = turkey_sd(in.at, stride);
    } else if (kind > 2.5) {
        d = rabbit_sd(in.at, stride);
    } else if (kind > 1.5) {
        d = deer_sd(in.at, stride);
    }
    // Not below the ground it stands on.
    let above = smoothstep(-0.8 * u.target_px, 0.8 * u.target_px,
        in.where_.y - near_ground(in.where_.x + in.offset));
    var c = vec3<f32>(0.018, 0.022, 0.032);
    if (srgb) {
        c = pow(c, vec3<f32>(2.2));
    }
    let cover = (1.0 - smoothstep(-px, px, d)) * above * 0.94 * in.look.z;
    return vec4<f32>(c * cover, cover);
}

@fragment
fn fs_visitor(in: VisitorOut) -> @location(0) vec4<f32> {
    return visitor_pixel(in, false);
}

@fragment
fn fs_visitor_srgb(in: VisitorOut) -> @location(0) vec4<f32> {
    return visitor_pixel(in, true);
}

// ---- a loon ------------------------------------------------------------
//
// One bird afloat on the lake, drawn over the finished picture as a small
// quad. The water does not move when the foreground fades, only the near
// bank does, so there is one copy; it goes behind the bank by the column, as
// the land would, blended between the two stretches of ground by the fade.

struct LoonOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    // Where the pixel is from the loon's waterline spot, in its lengths.
    @location(1) at: vec2<f32>,
    // One target pixel in its lengths, how far under it is, and the ring's age.
    @location(2) @interpolate(flat) look: vec3<f32>,
    // The ring's middle, in lengths from the quad's.
    @location(3) @interpolate(flat) ring_dx: f32,
};

@vertex
fn vs_loon(@builtin(vertex_index) i: u32) -> LoonOut {
    let aspect = u.res.x / u.res.y;
    let length_ = max(u.loon_place.w, 2.0 * u.target_px);
    let sunk = u.loon_more.x;
    let here = u.loon_place.x * aspect;
    let ring_here = u.loon_more.y * aspect;
    // Fully under, the quad stays with the ring it left.
    let centre = select(here, ring_here, sunk >= 0.999);
    let k = band_corner(i % 6u);
    let corner = vec2<f32>(f32(k & 1u), f32(k >> 1u));
    var out: LoonOut;
    out.at = vec2<f32>(mix(-4.6, 4.6, corner.x), mix(-0.9, 0.5, corner.y));
    out.look = vec3<f32>(u.target_px / length_, sunk, u.loon_more.z);
    out.ring_dx = (ring_here - centre) / length_;
    let p = vec2<f32>(centre, u.loon_place.y) + out.at * length_;
    out.uv = vec2<f32>(p.x / aspect + 0.5, 1.0 - p.y);
    out.pos = vec4<f32>(p.x / aspect * 2.0, p.y * 2.0 - 1.0, 0.0, 1.0);
    return out;
}

// The loon in profile, in its lengths: the waterline is y = 0, its head to
// the right. (Roughly the distance to it.)
fn loon_sd(q: vec2<f32>) -> f32 {
    var d = sd_ellipse(q, vec2<f32>(0.0, 0.0), vec2<f32>(0.5, 0.13));
    d = min(d, sd_capsule(q, vec2<f32>(-0.45, 0.01), vec2<f32>(-0.62, -0.01), 0.025));
    d = min(d, sd_capsule(q, vec2<f32>(0.36, 0.06), vec2<f32>(0.45, 0.29), 0.04));
    d = min(d, sd_ellipse(q, vec2<f32>(0.47, 0.31), vec2<f32>(0.07, 0.045)));
    d = min(d, sd_capsule(q, vec2<f32>(0.52, 0.31), vec2<f32>(0.66, 0.30), 0.014));
    return d;
}

fn loon_pixel(in: LoonOut, srgb: bool) -> vec4<f32> {
    let px = in.look.x;
    let sunk = in.look.y;
    let age = in.look.z;
    // Behind the near bank where it stands higher than the water here.
    let dims = textureDimensions(land_cols);
    let col = clamp(i32(in.uv.x * f32(dims.x)), 0, i32(dims.x) - 1);
    let col_px = (u.res.x / u.res.y) / f32(dims.x);
    let here = (1.0 - in.uv.y);
    var top_from = land_tops_at(col, false).z;
    var top_to = top_from;
    if (u.near_fade > 0.0) {
        top_to = land_tops_at(col, true).z;
    }
    let seen_from = smoothstep(top_from - col_px, top_from + col_px, here);
    let seen_to = smoothstep(top_to - col_px, top_to + col_px, here);
    let seen = mix(seen_from, seen_to, u.near_fade) * select(0.0, 1.0, u.horizon == 4u);

    let q = vec2<f32>(in.at.x * u.loon_place.z, in.at.y);
    // Sinking takes it down below its waterline, which hides the rest.
    let above = smoothstep(-px, px, in.at.y);
    let body = (1.0 - smoothstep(-px, px, loon_sd(q + vec2<f32>(0.0, sunk * 0.55)))) * above;
    // Its reflection: the same turned over, broken by ripples.
    let r = vec2<f32>(q.x + 0.02 * sin(in.at.y * 70.0), -in.at.y);
    let mirror = (1.0 - smoothstep(-px, px, loon_sd(r + vec2<f32>(0.0, sunk * 0.55))))
        * (1.0 - above) * 0.3 * (1.0 - sunk);
    var c = vec3<f32>(0.012, 0.017, 0.028);
    var glint = vec3<f32>(0.0);
    if (age < 1.0) {
        let rr = 0.3 + 2.8 * age;
        let e = length(vec2<f32>((in.at.x - in.ring_dx) / rr, in.at.y / (0.2 * rr)));
        let d = (e - 1.0) * rr * 0.2;
        glint = vec3<f32>(0.10, 0.135, 0.18) * (1.0 - age) * (1.0 - age) * exp(-d * d / 0.0016);
    }
    if (srgb) {
        c = pow(c, vec3<f32>(2.2));
        glint = pow(glint, vec3<f32>(2.2));
    }
    let cover = max(body * 0.95, mirror) * seen;
    return vec4<f32>(c * cover + glint * seen, cover);
}

@fragment
fn fs_loon(in: LoonOut) -> @location(0) vec4<f32> {
    return loon_pixel(in, false);
}

@fragment
fn fs_loon_srgb(in: LoonOut) -> @location(0) vec4<f32> {
    return loon_pixel(in, true);
}

// ---- fireworks -------------------------------------------------------
//
// Like the shooting star, each burst is its own small draw at the target's
// resolution, only while it shows. Its sparks fly straight out from a centre
// that falls, so a pixel need only look at the sparks nearest its own angle.

const SPARKS: i32 = 48;

struct BurstOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) burst: u32,
};

// A rectangle around burst `i / 6`'s sparks; no area when there is none.
@vertex
fn vs_burst(@builtin(vertex_index) i: u32) -> BurstOut {
    let n = i / 6u;
    let place = u.bursts[n].place;
    var out: BurstOut;
    out.burst = n;
    if (place.z <= 0.0) {
        out.pos = vec4<f32>(0.0, 0.0, 0.0, 1.0);
        return out;
    }
    let aspect = u.res.x / u.res.y;
    let c = vec2<f32>(place.x * aspect, place.y);
    // Room for the glow, and below for the sparks' fall.
    let lo = c - vec2<f32>(place.z, 1.45 * place.z) - 0.03;
    let hi = c + vec2<f32>(place.z, place.z) + 0.03;
    let k = band_corner(i % 6u);
    let p = vec2<f32>(select(lo.x, hi.x, (k & 1u) == 1u), select(lo.y, hi.y, (k >> 1u) == 1u));
    out.uv = vec2<f32>(p.x / aspect + 0.5, 1.0 - p.y);
    out.pos = vec4<f32>(out.uv.x * 2.0 - 1.0, p.y * 2.0 - 1.0, 0.0, 1.0);
    return out;
}

// How far a spark has flown by age `a`, as a share of its whole flight: fast
// at first, then slowing.
fn spark_flight(a: f32) -> f32 {
    return (1.0 - exp(-4.0 * a)) / (1.0 - exp(-4.0));
}

// How brightly spark `k` of burst `id` shows at `d` from the burst's centre,
// its head and tail at most `head` and `tail` out.
fn spark(d: vec2<f32>, k: i32, id: i32, head: f32, tail: f32, width: f32, age: f32) -> f32 {
    let cell = vec2<i32>((k + SPARKS) % SPARKS, id);
    let angle = (f32(k) + 0.9 * (hash2(cell, 6007u) - 0.5)) * 6.2831853 / f32(SPARKS);
    let speed = 0.3 + 0.7 * pow(hash2(cell, 6011u), 0.6);
    let dir = vec2<f32>(cos(angle), sin(angle));
    let along = clamp(dot(d, dir), tail * speed, head * speed);
    let off = length(d - dir * along);
    let to_head = (along - tail * speed) / max((head - tail) * speed, 0.0001);
    // Late in its life each spark glints on and off.
    let glint = hash2(cell + vec2<i32>(0, i32(age * 40.0)), 6029u);
    return exp(-off * off / (width * width)) * (0.15 + 0.85 * to_head * to_head)
        * (1.0 - 0.6 * step(0.6, age) * glint);
}

fn burst_light(p: vec2<f32>, px: f32, b: BurstData) -> vec3<f32> {
    let radius = b.place.z;
    let age = b.place.w;
    let aspect = u.res.x / u.res.y;
    let d = p - vec2<f32>(b.place.x * aspect, b.place.y - 0.45 * radius * age * age);
    let width = max(0.0009, 0.75 * px);
    let head = radius * spark_flight(age);
    let dist = length(d);
    if (dist > head + 3.0 * width || dist < 0.00001) {
        return vec3<f32>(0.0);
    }
    let tail = radius * spark_flight(max(age - 0.22, 0.0));
    let nearest = i32(floor(atan2(d.y, d.x) / 6.2831853 * f32(SPARKS) + 0.5));
    let id = i32(b.tint.w * 65535.0);
    // (Written out, not looped: see CLAUDE.md on loops.)
    let best = max(
        spark(d, nearest - 1, id, head, tail, width, age),
        max(spark(d, nearest, id, head, tail, width, age), spark(d, nearest + 1, id, head, tail, width, age)),
    );
    // White-hot at first, then its own colour, then gone.
    let color = mix(b.tint.rgb, vec3<f32>(1.0), 0.3 * (1.0 - age) * (1.0 - age));
    let fade = smoothstep(0.0, 0.05, age) * pow(1.0 - age, 1.2);
    return color * (1.8 * best * fade);
}

// The light to lay over the picture, encoded; black where the land hides it.
fn burst_pixel(in: BurstOut) -> vec3<f32> {
    let p = screen_pos(in.uv);
    let px = (u.res.x / u.res.y) / f32(textureDimensions(land_cols).x);
    if (land_hides(in.uv, p, px)) {
        return vec3<f32>(0.0);
    }
    return encode(burst_light(p, px, u.bursts[in.burst]));
}

@fragment
fn fs_burst(in: BurstOut) -> @location(0) vec4<f32> {
    return vec4<f32>(burst_pixel(in), 1.0);
}

@fragment
fn fs_burst_srgb(in: BurstOut) -> @location(0) vec4<f32> {
    return vec4<f32>(pow(burst_pixel(in), vec3<f32>(2.2)), 1.0);
}

// ---- falling snow ------------------------------------------------------
//
// One small quad per flake, drawn over everything at the target's own
// resolution, only while it snows. Each flake falls a whole number of screen
// heights in one loop of u.loop_clock and sways as it goes.

struct FlakeOut {
    @builtin(position) pos: vec4<f32>,
    // Where the pixel is from the flake's middle, in target pixels.
    @location(0) at: vec2<f32>,
    // The flake's radius in target pixels, and how brightly it shows.
    @location(1) @interpolate(flat) look: vec2<f32>,
};

@vertex
fn vs_flake(@builtin(vertex_index) i: u32) -> FlakeOut {
    let n = i32(i / 6u);
    let aspect = u.res.x / u.res.y;
    // Bigger flakes are nearer: softer, and falling faster.
    let size = hash2(vec2<i32>(n, 0), 6101u);
    let falls = floor(14.0 + 10.0 * size + 6.0 * hash2(vec2<i32>(n, 1), 6101u));
    let sways = floor(60.0 + 60.0 * hash2(vec2<i32>(n, 2), 6101u));
    // (fract first, so that the loop closes exactly.)
    let fallen = fract(hash2(vec2<i32>(n, 3), 6101u) + fract(u.loop_clock * falls));
    let sway = 0.006 * sin(6.2831853 * (hash2(vec2<i32>(n, 4), 6101u) + fract(u.loop_clock * sways)));
    let centre = vec2<f32>((hash2(vec2<i32>(n, 5), 6101u) - 0.5) * aspect + sway, 1.02 - 1.04 * fallen);
    let radius = max(1.0, (0.0011 + 0.0019 * size * size) / u.target_px);
    // Flakes join one by one as it thickens and leave as it thins.
    let turn = 0.7 * hash2(vec2<i32>(n, 6), 6101u);
    let shows = smoothstep(turn, turn + 0.3, u.snowfall) * (0.75 - 0.3 * size);

    let k = band_corner(i % 6u);
    let corner = vec2<f32>(f32(k & 1u), f32(k >> 1u)) * 2.0 - 1.0;
    var out: FlakeOut;
    out.at = corner * (radius + 1.5);
    out.look = vec2<f32>(radius, shows);
    let p = centre + out.at * u.target_px;
    out.pos = vec4<f32>(p.x / aspect * 2.0, p.y * 2.0 - 1.0, 0.0, 1.0);
    return out;
}

// The flake's light, encoded, laid over the picture like the rest.
fn flake_pixel(in: FlakeOut) -> vec3<f32> {
    let r = in.look.x;
    return vec3<f32>(0.85, 0.9, 1.0) * (in.look.y * exp(-dot(in.at, in.at) / (r * r)));
}

@fragment
fn fs_flake(in: FlakeOut) -> @location(0) vec4<f32> {
    return vec4<f32>(flake_pixel(in), 1.0);
}

@fragment
fn fs_flake_srgb(in: FlakeOut) -> @location(0) vec4<f32> {
    return vec4<f32>(pow(flake_pixel(in), vec3<f32>(2.2)), 1.0);
}

// ---- fireflies -----------------------------------------------------------
//
// Summer's: one small quad each, drawn over the finished picture at the
// target's own resolution. Each wanders about a home just over the near ground
// and blinks, a whole number of times in one loop of u.loop_clock.

struct FireflyOut {
    @builtin(position) pos: vec4<f32>,
    // Where the pixel is from its middle, in target pixels.
    @location(0) at: vec2<f32>,
    // Its radius in target pixels, and how brightly it glows now.
    @location(1) @interpolate(flat) look: vec2<f32>,
};

fn firefly_hash(n: i32, salt: i32) -> f32 {
    return hash2(vec2<i32>(n, salt), 7717u);
}

// Where something that goes round `rounds` times in the loop is now, 0..1,
// from its own start. (fract first, so that the loop closes exactly.)
fn firefly_cycle(n: i32, salt: i32, rounds: f32) -> f32 {
    return fract(firefly_hash(n, salt) + fract(u.loop_clock * rounds));
}

@vertex
fn vs_firefly(@builtin(vertex_index) i: u32) -> FireflyOut {
    let n = i32(i / 6u);
    let aspect = u.res.x / u.res.y;
    // Two wanders each way, slow and slower, so that no path is a circle.
    let a = floor(14.0 + 14.0 * firefly_hash(n, 0));
    let b = floor(20.0 + 14.0 * firefly_hash(n, 1));
    let turn = 6.2831853;
    let wander = vec2<f32>(
        0.022 * sin(turn * firefly_cycle(n, 2, a))
            + 0.007 * sin(turn * firefly_cycle(n, 3, 2.0 * b + 1.0)),
        0.011 * sin(turn * firefly_cycle(n, 4, b))
            + 0.004 * sin(turn * firefly_cycle(n, 5, 3.0 * a)));
    var across = (firefly_hash(n, 6) - 0.5) * aspect;
    if (u.horizon == 4u) {
        // On the lake they keep to the near bank, off the water.
        across = land_side() * mix(0.2, 0.5 * aspect, firefly_hash(n, 6));
    }
    // Its home is a little above the near ground there, and moves with the
    // ground as the foreground fades to another stretch.
    var ground = near_ground(across + u.near_from);
    if (u.near_fade > 0.0) {
        ground = mix(ground, near_ground(across + u.near_to), u.near_fade);
    }
    let home = vec2<f32>(across, ground + 0.008 + 0.038 * firefly_hash(n, 7));

    // It glows for the first three tenths of each blink and is dark after.
    let blinks = floor(60.0 + 50.0 * firefly_hash(n, 8));
    let q = firefly_cycle(n, 9, blinks) / 0.3;
    let level = smoothstep(0.0, 0.35, q) * (1.0 - smoothstep(0.5, 1.0, q));
    // They come out one by one in June and go in one by one in August.
    let due = 0.7 * firefly_hash(n, 10);
    let glow = level * smoothstep(due, due + 0.3, u.fireflies);
    let radius = max(1.0, (0.0013 + 0.0006 * firefly_hash(n, 11)) / u.target_px);

    let k = band_corner(i % 6u);
    let corner = vec2<f32>(f32(k & 1u), f32(k >> 1u)) * 2.0 - 1.0;
    var out: FireflyOut;
    // (A dark one gets no pixels at all.)
    out.at = corner * select(0.0, 4.0 * radius + 1.0, glow > 0.0);
    out.look = vec2<f32>(radius, glow);
    let p = home + wander + out.at * u.target_px;
    out.pos = vec4<f32>(p.x / aspect * 2.0, p.y * 2.0 - 1.0, 0.0, 1.0);
    return out;
}

// A bright middle in a faint halo, yellow-green, encoded.
fn firefly_pixel(in: FireflyOut) -> vec3<f32> {
    let d = dot(in.at, in.at) / (in.look.x * in.look.x);
    let light = in.look.y * (0.82 * exp(-d) + 0.18 * exp(-d / 4.0));
    return vec3<f32>(0.78, 1.0, 0.3) * light;
}

@fragment
fn fs_firefly(in: FireflyOut) -> @location(0) vec4<f32> {
    return vec4<f32>(firefly_pixel(in), 1.0);
}

@fragment
fn fs_firefly_srgb(in: FireflyOut) -> @location(0) vec4<f32> {
    return vec4<f32>(pow(firefly_pixel(in), vec3<f32>(2.2)), 1.0);
}

// ---- things drifting by --------------------------------------------------
//
// Hearts, lanterns, petals, leaves, shamrocks, maple leaves, confetti and
// embers, drifting up or down through the whole picture as light. Shape
// (u.drift_a.x): 1 heart, 2 shamrock, 3 petal, 4 leaf, 5 maple, 6 lantern,
// 7 confetti, 8 ember.

struct DriftOut {
    @builtin(position) pos: vec4<f32>,
    // Where the pixel is from the middle, in radii.
    @location(0) at: vec2<f32>,
    // How brightly it shows, its shape, its turn (radians), and its radius
    // in target pixels.
    @location(1) @interpolate(flat) look: vec4<f32>,
    @location(2) @interpolate(flat) colour: vec3<f32>,
    // How far along its journey it is, 0..1.
    @location(3) @interpolate(flat) along: f32,
};

fn drift_hash(n: i32, salt: i32) -> f32 {
    return hash2(vec2<i32>(n, salt), 6301u);
}

@vertex
fn vs_drift(@builtin(vertex_index) i: u32) -> DriftOut {
    let n = i32(i / 6u);
    let aspect = u.res.x / u.res.y;
    let shape = u32(u.drift_a.x + 0.5);
    let rising = u.drift_a.z > 0.5;
    let size = drift_hash(n, 0);
    // How many times it crosses the screen in one turn of the 600-second
    // clock, and how big it is, by shape.
    var crossings = 16.0;
    var radius_h = 0.01;
    switch (shape) {
        case 1u: { crossings = 18.0; radius_h = 0.011; }
        case 2u: { crossings = 15.0; radius_h = 0.009; }
        case 3u: { crossings = 14.0; radius_h = 0.0065; }
        case 4u: { crossings = 13.0; radius_h = 0.010; }
        case 5u: { crossings = 13.0; radius_h = 0.011; }
        case 6u: { crossings = 8.0; radius_h = 0.011; }
        case 7u: { crossings = 24.0; radius_h = 0.007; }
        default: { crossings = 28.0; radius_h = 0.0045; }
    }
    let cycles = floor(crossings * (0.75 + 0.5 * size));
    let along = fract(drift_hash(n, 1) + fract(u.loop_clock * cycles));
    let sways = floor(70.0 + 50.0 * drift_hash(n, 2));
    let sway = 0.012 * sin(6.2831853 * (drift_hash(n, 3) + fract(u.loop_clock * sways)));
    // Leaves and petals are blown a little to one side as they fall.
    let wind = select(-1.0, 1.0, (u.seed & 1u) == 0u) * 0.14;
    let falls = shape == 3u || shape == 4u || shape == 5u || shape == 7u;
    let lean = select(0.0, wind * (along - 0.5), falls);
    let x = (drift_hash(n, 4) - 0.5) * aspect + sway + lean;
    let y = select(1.03 - 1.06 * along, -0.03 + 1.06 * along, rising);
    let spins = floor(20.0 + 40.0 * drift_hash(n, 5));
    let turn = select(0.35 * sin(6.2831853 * (drift_hash(n, 6) + fract(u.loop_clock * sways))),
        6.2831853 * (drift_hash(n, 6) + fract(u.loop_clock * spins)), shape >= 3u && shape != 6u);
    let radius = max(1.5, radius_h * (0.7 + 0.6 * size) / u.target_px);
    // They join one by one as the festival builds.
    let due = 0.9 * drift_hash(n, 7);
    let shows = smoothstep(due, due + 0.1, u.drift_a.y);
    var colour = u.drift_b.xyz;
    if (u.drift_b.w > 0.5) {
        colour = select(vec3<f32>(1.0, 0.8, 0.4), festival_bulb(drift_hash(n, 8)), u.festival.x > 0.5);
    }

    let k = band_corner(i % 6u);
    let corner = vec2<f32>(f32(k & 1u), f32(k >> 1u)) * 2.0 - 1.0;
    var out: DriftOut;
    // (One that does not show gets no pixels at all.)
    out.at = corner * select(0.0, 1.7, shows > 0.0);
    out.look = vec4<f32>(shows, f32(shape), turn, radius);
    out.colour = colour;
    out.along = along;
    let p = vec2<f32>(x, y) + out.at * radius * u.target_px;
    out.pos = vec4<f32>(p.x / aspect * 2.0, p.y * 2.0 - 1.0, 0.0, 1.0);
    return out;
}

// How far `p` (in radii) is outside the shape, and how strong a light it is.
fn drift_shape(shape: u32, p: vec2<f32>) -> vec2<f32> {
    switch (shape) {
        case 1u: {   // heart
            return vec2<f32>(sd_heart(vec2<f32>(p.x * 0.78, (p.y + 0.78) * 0.62)) * 1.3, 0.9);
        }
        case 2u: {   // shamrock
            let d = min(min(length(p - vec2<f32>(0.0, 0.4)) - 0.34, length(p - vec2<f32>(-0.36, -0.02)) - 0.34),
                min(length(p - vec2<f32>(0.36, -0.02)) - 0.34, sd_capsule(p, vec2<f32>(0.0, -0.1), vec2<f32>(0.14, -0.88), 0.07)));
            return vec2<f32>(d, 0.75);
        }
        case 3u: {   // petal
            return vec2<f32>((length(p / vec2<f32>(0.55, 1.0)) - 1.0) * 0.5, 0.7);
        }
        case 4u: {   // leaf
            let w = 0.5 * (1.0 - p.y * p.y);
            return vec2<f32>(min(max(abs(p.x) - w, abs(p.y) - 1.0), sd_capsule(p, vec2<f32>(0.0, -0.9), vec2<f32>(0.0, -1.3), 0.06)), 0.7);
        }
        case 5u: {   // maple leaf
            let a = atan2(p.x, p.y);
            let leaf = length(p - vec2<f32>(0.0, 0.1)) - 0.82 * (0.5 + 0.5 * abs(cos(2.5 * a)));
            return vec2<f32>(min(leaf, sd_capsule(p, vec2<f32>(0.0, -0.3), vec2<f32>(0.0, -0.9), 0.06)), 0.75);
        }
        case 6u: {   // lantern
            let body = (length((p - vec2<f32>(0.0, 0.05)) / vec2<f32>(0.62, 0.8)) - 1.0) * 0.55;
            return vec2<f32>(body, 1.3);
        }
        case 7u: {   // a bit of confetti, fluttering
            let flip = max(0.12, abs(cos(p.x * 0.0 + 1.0)));
            return vec2<f32>(max(abs(p.x) - 0.5 * flip, abs(p.y) - 0.9), 0.9);
        }
        default: {   // an ember
            return vec2<f32>(length(p) - 0.6, 1.2);
        }
    }
}

// ---- a flying saucer -----------------------------------------------------
//
// On the odd surprising day, a saucer hangs in the upper sky and darts about.
// It is one small quad of its own, at u.ufo.xy (x as a fraction of the
// width from the centre, y in screen heights up) and as bright as u.ufo.z.

struct UfoOut {
    @builtin(position) pos: vec4<f32>,
    // Where the pixel is from the middle, in radii.
    @location(0) at: vec2<f32>,
    // Its radius in target pixels.
    @location(1) @interpolate(flat) radius: f32,
};

@vertex
fn vs_ufo(@builtin(vertex_index) i: u32) -> UfoOut {
    let aspect = u.res.x / u.res.y;
    let radius = 0.016 / u.target_px;
    let k = band_corner(i % 6u);
    let corner = vec2<f32>(f32(k & 1u), f32(k >> 1u)) * 2.0 - 1.0;
    var out: UfoOut;
    out.at = corner * select(0.0, 1.7, u.ufo.z > 0.0);
    out.radius = radius;
    let p = vec2<f32>(u.ufo.x * aspect, u.ufo.y) + out.at * radius * u.target_px;
    out.pos = vec4<f32>(p.x / aspect * 2.0, p.y * 2.0 - 1.0, 0.0, 1.0);
    return out;
}

// One of the saucer's rim lights at `x` along its hull, the `i`th of a ring
// that chases round.
fn ufo_lamp(p: vec2<f32>, x: f32, i: f32) -> vec3<f32> {
    let d = p - vec2<f32>(x, -0.06 - 0.06 * (1.0 - x * x));
    let pulse = 0.35 + 0.65 * max(0.0, sin(u.time * 7.0 - i * 1.25));
    let hue = vec3<f32>(1.0, 0.85, 0.35) * (1.0 - fract(i * 0.5)) + vec3<f32>(0.4, 1.0, 0.7) * fract(i * 0.5);
    return hue * (pulse * 1.5 * exp(-dot(d, d) / 0.004));
}

// The saucer: a flat hull with a glass dome, a chase of lights round its
// rim, and a faint glow. `p` is in radii (the hull is 1 wide, 0.32 high).
fn ufo_pixel(p: vec2<f32>, shows: f32, radius: f32) -> vec3<f32> {
    let aa = 1.0 / radius;
    let hull = (length(p / vec2<f32>(1.0, 0.3)) - 1.0) * 0.3;
    let dome = (length((p - vec2<f32>(0.0, 0.14)) / vec2<f32>(0.44, 0.42)) - 1.0) * 0.42;
    let body = 1.0 - smoothstep(-aa, aa, hull);
    let glass = 1.0 - smoothstep(-aa, aa, dome);
    // The metal catches light on top; the glass is a pale green.
    var light = vec3<f32>(0.5, 0.58, 0.62) * (body * (0.35 + 0.5 * clamp(p.y * 4.0 + 0.5, 0.0, 1.0)));
    light = mix(light, vec3<f32>(0.4, 0.8, 0.65) * (0.5 + 0.5 * clamp(p.y * 2.0, 0.0, 1.0)), glass * 0.85);
    light += ufo_lamp(p, -0.78, 0.0) + ufo_lamp(p, -0.39, 1.0) + ufo_lamp(p, 0.0, 2.0)
        + ufo_lamp(p, 0.39, 3.0) + ufo_lamp(p, 0.78, 4.0);
    // A soft glow, stronger below.
    let r2 = dot(p / vec2<f32>(1.5, 1.0), p / vec2<f32>(1.5, 1.0));
    light += vec3<f32>(0.25, 0.8, 0.55) * (0.22 * exp(-r2 * 1.8)) * (1.0 + 0.5 * clamp(-p.y * 2.0, 0.0, 1.0));
    return light * (shows * 0.85);
}

fn ufo_light(in: UfoOut) -> vec3<f32> {
    return ufo_pixel(in.at, u.ufo.z, in.radius);
}

@fragment
fn fs_ufo(in: UfoOut) -> @location(0) vec4<f32> {
    return vec4<f32>(ufo_light(in), 1.0);
}

@fragment
fn fs_ufo_srgb(in: UfoOut) -> @location(0) vec4<f32> {
    return vec4<f32>(pow(ufo_light(in), vec3<f32>(2.2)), 1.0);
}

fn drift_pixel(in: DriftOut) -> vec3<f32> {
    let shows = in.look.x;
    if (shows <= 0.0) {
        return vec3<f32>(0.0);
    }
    let shape = u32(in.look.y + 0.5);
    let s = sin(in.look.z);
    let c = cos(in.look.z);
    var p = vec2<f32>(c * in.at.x - s * in.at.y, s * in.at.x + c * in.at.y);
    // Confetti flutters: its width swings between thin and full.
    if (shape == 7u) {
        p.x = p.x / max(0.18, abs(cos(in.look.z * 0.5)));
    }
    let aa = 1.0 / in.look.w;
    let sd = drift_shape(shape, p);
    let body = 1.0 - smoothstep(-aa, aa, sd.x);
    var light = in.colour * (body * sd.y);
    let r2 = dot(in.at, in.at);
    if (shape == 6u) {
        // A paper lantern glows: a warm halo round it, and a flicker.
        let flick = 0.88 + 0.12 * sin(u.time * 3.1 + in.look.z * 7.0);
        // (Brighter and warmer in the middle, where the flame is.)
        light = (light * (0.7 + 0.5 * exp(-r2 * 2.0)) * mix(vec3<f32>(1.0), vec3<f32>(1.0, 0.85, 0.5), body * exp(-r2 * 2.5))
            + in.colour * (0.4 * exp(-r2 * 1.6))) * flick;
    } else if (shape == 8u) {
        // An ember cools as it rises, and glitters.
        let flick = 0.7 + 0.3 * sin(u.time * 11.0 + in.look.z * 13.0);
        light = (light + in.colour * (0.5 * exp(-r2 * 2.5))) * flick * (1.0 - 0.6 * in.along);
    } else {
        light = light + in.colour * (0.12 * exp(-r2 * 3.0));
    }
    return light * (shows * 0.8);
}

@fragment
fn fs_drift(in: DriftOut) -> @location(0) vec4<f32> {
    return vec4<f32>(drift_pixel(in), 1.0);
}

@fragment
fn fs_drift_srgb(in: DriftOut) -> @location(0) vec4<f32> {
    return vec4<f32>(pow(drift_pixel(in), vec3<f32>(2.2)), 1.0);
}

// ---- halloween -----------------------------------------------------------
//
// Jack-o'-lanterns round the cabin and bats against the sky, drawn over the
// finished picture at the target's own resolution. They are solid things, so
// they cover what is behind them (premultiplied), and their light adds to it.

const PUMPKINS: i32 = 7;   // (mod.rs must agree)

struct PumpkinOut {
    @builtin(position) pos: vec4<f32>,
    // Where the pixel is from its middle, in its radius, y up.
    @location(0) at: vec2<f32>,
    // One target pixel in its radius, how brightly its candle burns, and how
    // much of it is there.
    @location(1) @interpolate(flat) look: vec3<f32>,
};

@vertex
fn vs_pumpkin(@builtin(vertex_index) i: u32) -> PumpkinOut {
    let quad = i32(i / 6u);
    let n = quad % PUMPKINS;
    // The cabin's stretch of ground and, while the foreground fades, the one
    // it is going to: a set for each, so that none of them slides.
    let going = quad >= PUMPKINS;
    let offset = select(u.near_from, u.near_to, going);
    let weight = select(1.0 - u.near_fade, u.near_fade, going);
    // Screen heights from the cabin's middle, by the door first: clear of the
    // window and of each other.
    var spots = array<f32, 7>(0.009, -0.027, 0.024, -0.044, 0.041, -0.07, 0.079);
    // And how far in front of the ground line each stands: the nearer ones
    // lower and a little bigger, so that they do not sit in a row.
    var nearer = array<f32, 7>(0.002, 0.006, 0.0, 0.004, 0.008, 0.001, 0.005);
    let across = cabin_x(offset) + spots[n];
    // (Never under a pixel and a half, for the settings preview.)
    let size = 0.0048 + 0.0012 * hash2(vec2<i32>(n, 0), 6131u) + 0.18 * nearer[n];
    let r = max(size, 1.5 * u.target_px);
    // (All of it on the screen, however low the ground.)
    let y = max(near_ground(across + offset) + 0.45 * r - nearer[n], r);
    let centre = vec2<f32>(across, y);
    // The candle flickers, a whole number of times in the loop.
    let rounds = floor(500.0 + 300.0 * hash2(vec2<i32>(n, 1), 6131u));
    let start = hash2(vec2<i32>(n, 2), 6131u);
    let flame = 0.86
        + 0.09 * sin(6.2831853 * fract(start + fract(u.loop_clock * rounds)))
        + 0.05 * sin(6.2831853 * fract(start + fract(u.loop_clock * (2.0 * rounds + 137.0))));
    let solid = select(0.0, weight, u.halloween * 7.0 > f32(n) + 0.001);

    let k = band_corner(i % 6u);
    let corner = vec2<f32>(f32(k & 1u), f32(k >> 1u)) * 2.0 - 1.0;
    var out: PumpkinOut;
    out.at = corner * select(0.0, 3.0, solid > 0.0);
    out.look = vec3<f32>(u.target_px / r, flame, solid);
    let p = centre + out.at * r;
    let aspect = u.res.x / u.res.y;
    out.pos = vec4<f32>(p.x / aspect * 2.0, p.y * 2.0 - 1.0, 0.0, 1.0);
    return out;
}

// The pumpkin, premultiplied: its colour and how much it covers, then the
// light round it, which covers nothing.
fn pumpkin_pixel(in: PumpkinOut, srgb: bool) -> vec4<f32> {
    let px = in.look.x;
    let q = in.at;
    // A squat body with a stalk.
    let body = 1.0 - smoothstep(-px, px, length(q / vec2<f32>(1.15, 0.92)) - 1.0);
    let stalk = max(abs(q.x - 0.05) - 0.13, abs(q.y - 1.02) - 0.26);
    let stem = (1.0 - smoothstep(-px, px, stalk)) * (1.0 - body);
    // Ribbed, and warmer in the middle where the candle stands.
    let rib = 0.82 + 0.18 * cos(q.x * 5.5);
    var c = vec3<f32>(0.66, 0.27, 0.03)
        * (rib * (0.75 + 0.25 * in.look.y) * (1.0 + 0.3 * exp(-dot(q, q))));
    // Two triangle eyes and a jagged grin, where there are pixels enough for
    // them; a smaller pumpkin only glows.
    let eye = vec2<f32>(abs(q.x) - 0.42, q.y - 0.2);
    let eyes = max(-eye.y - 0.14, 1.5 * abs(eye.x) + eye.y - 0.22);
    let lip = abs(q.y + 0.4 - 0.34 * q.x * q.x) - (0.13 + 0.07 * cos(q.x * 14.0));
    let face = 1.0 - smoothstep(-px, px, min(eyes, max(lip, abs(q.x) - 0.68)));
    let light = vec3<f32>(1.0, 0.82, 0.32) * in.look.y;
    let detail = 1.0 - smoothstep(0.22, 0.4, px);
    c = mix(mix(c, light, 0.35), mix(c, light, face), detail);
    c = mix(c, vec3<f32>(0.12, 0.13, 0.05), stem);

    var spill = vec3<f32>(0.11, 0.05, 0.008) * (in.look.y * exp(-dot(q, q) / 1.3));
    if (srgb) {
        c = pow(c, vec3<f32>(2.2));
        spill = pow(spill, vec3<f32>(2.2));
    }
    let cover = max(body, stem);
    return vec4<f32>(c * cover + spill * (1.0 - cover), cover) * in.look.z;
}

@fragment
fn fs_pumpkin(in: PumpkinOut) -> @location(0) vec4<f32> {
    return pumpkin_pixel(in, false);
}

@fragment
fn fs_pumpkin_srgb(in: PumpkinOut) -> @location(0) vec4<f32> {
    return pumpkin_pixel(in, true);
}

struct BatOut {
    @builtin(position) pos: vec4<f32>,
    // Where the pixel is from its middle, in half wingspans, y up.
    @location(0) at: vec2<f32>,
    // One target pixel in half wingspans, where its wings are (-1..1), and
    // how much of it is there.
    @location(1) @interpolate(flat) look: vec3<f32>,
};

fn bat_hash(n: i32, salt: i32) -> f32 {
    return hash2(vec2<i32>(n, salt), 6151u);
}

// A sine that goes round `rounds` times in the loop, from the bat's own start.
fn bat_wave(n: i32, salt: i32, rounds: f32) -> f32 {
    return sin(6.2831853 * fract(bat_hash(n, salt) + fract(u.loop_clock * rounds)));
}

@vertex
fn vs_bat(@builtin(vertex_index) i: u32) -> BatOut {
    let n = i32(i / 6u);
    let aspect = u.res.x / u.res.y;
    // It crosses the sky in seven tenths of its round and is away the rest.
    let rounds = floor(24.0 + 14.0 * bat_hash(n, 0));
    let across = fract(bat_hash(n, 1) + fract(u.loop_clock * rounds)) / 0.7;
    let way = select(-1.0, 1.0, bat_hash(n, 2) < 0.5);
    // Fluttering as it goes.
    let slow = floor(250.0 + 100.0 * bat_hash(n, 3));
    let quick = floor(600.0 + 200.0 * bat_hash(n, 4));
    let centre = vec2<f32>(
        way * (across - 0.5) * (aspect + 0.1) + 0.012 * bat_wave(n, 5, quick),
        0.46 + 0.28 * bat_hash(n, 6) + 0.035 * bat_wave(n, 7, slow)
            + 0.012 * bat_wave(n, 8, quick));
    let span = max(0.009 + 0.004 * bat_hash(n, 9), 2.5 * u.target_px);
    let beat = bat_wave(n, 10, floor(2200.0 + 600.0 * bat_hash(n, 11)));
    // They come one by one as the 31st nears.
    let due = 0.3 + 0.1 * f32(n);
    let solid = smoothstep(due, due + 0.2, u.halloween) * select(0.0, 1.0, across < 1.0);

    let k = band_corner(i % 6u);
    let corner = vec2<f32>(f32(k & 1u), f32(k >> 1u)) * 2.0 - 1.0;
    var out: BatOut;
    out.at = corner * vec2<f32>(1.15, 0.9) * select(0.0, 1.0, solid > 0.0);
    out.look = vec3<f32>(u.target_px / span, beat, solid);
    let p = centre + out.at * span;
    out.pos = vec4<f32>(p.x / aspect * 2.0, p.y * 2.0 - 1.0, 0.0, 1.0);
    return out;
}

// A dark body with ears, and scalloped wings that lift and fall.
fn bat_pixel(in: BatOut, srgb: bool) -> vec4<f32> {
    let px = in.look.x;
    let x = abs(in.at.x);
    let y = in.at.y - 0.45 * in.look.y * x;
    let taper = max(1.0 - x, 0.0);
    let top = 0.04 + 0.24 * taper;
    let bottom = -(0.08 + 0.22 * taper) * (0.55 + 0.45 * abs(cos(x * 7.85)));
    let wing = smoothstep(-px, px, top - y) * smoothstep(-px, px, y - bottom)
        * smoothstep(-px, px, 1.0 - x);
    let body = 1.0 - smoothstep(-px, px, (length(in.at / vec2<f32>(0.17, 0.3)) - 1.0) * 0.17);
    let ear = 1.0 - smoothstep(-px, px, length(vec2<f32>(x - 0.09, in.at.y - 0.3)) - 0.07);
    var c = vec3<f32>(0.02, 0.03, 0.05);
    if (srgb) {
        c = pow(c, vec3<f32>(2.2));
    }
    let cover = max(wing, max(body, ear)) * 0.92 * in.look.z;
    return vec4<f32>(c * cover, cover);
}

@fragment
fn fs_bat(in: BatOut) -> @location(0) vec4<f32> {
    return bat_pixel(in, false);
}

@fragment
fn fs_bat_srgb(in: BatOut) -> @location(0) vec4<f32> {
    return bat_pixel(in, true);
}
