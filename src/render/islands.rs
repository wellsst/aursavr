//! The Realistic aurora's "islands": where each patch of light is, and what
//! shape it has, at one moment.
//!
//! The aurora is a few separate, short, thin, vertical sheets of light, each
//! standing on its own curve drawn on the "ceiling" (the horizontal plane at
//! the aurora's lowest altitude; x to the right, z away from the viewer, who
//! is under the origin). Each island lives for a while in its own part of
//! the sky, growing from nothing and fading back to nothing, and is then
//! reborn elsewhere with a new shape: one generation it sweeps sideways,
//! the next it curls up, the next it is a patch that pulses in place.
//!
//! They are the same for every pixel, so they are worked out here, once per
//! frame, and handed to the shader as uniforms (see `island_light` in
//! aurora.wgsl, which draws them).

use crate::scene::{Dance, Detail, SceneParams};
use std::f32::consts::TAU;

/// The most islands any level draws. Must match `ISLANDS` in aurora.wgsl.
pub const MAX_ISLANDS: usize = 5;

/// One island, as the shader wants it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Island {
    /// Its centre on the ceiling, in its own frame: x along it, y across,
    /// mirrored (`m` = -1) if need be so that its parabola bends toward -y.
    pub b: [f32; 2],
    /// Cosine and sine of its heading.
    pub rot: [f32; 2],
    /// Curvature of its parabola in that frame (never negative).
    pub k: f32,
    /// 1, or -1 if the frame is mirrored.
    pub m: f32,
    /// Half-length.
    pub len: f32,
    /// Half-thickness of the sheet.
    pub wid: f32,
    /// Brightness; 0 when it is away.
    pub lum: f32,
    /// Size of the ripples along it.
    pub amp: f32,
    /// Where the ripples are.
    pub phase: f32,
    /// 0 smooth glow .. 1 broken up into rays.
    pub rays: f32,
    /// Slides its rays along (and tells islands apart).
    pub drift: f32,
    /// The ripple's second harmonic (cosine and sine parts).
    pub lilt: [f32; 2],
}

impl Island {
    /// Four vec4s, in the order of `IslandData` in aurora.wgsl.
    pub fn packed(&self) -> [[f32; 4]; 4] {
        [
            [self.b[0], self.b[1], self.rot[0], self.rot[1]],
            [self.k, self.m, self.len, self.wid],
            [self.lum, self.amp, self.phase, self.rays],
            [self.drift, self.lilt[0], self.lilt[1], 0.0],
        ]
    }
}

/// How many islands a dance draws at a detail level. A lighter level draws
/// the first few of the richer level's islands, unchanged, so the levels
/// show the same sky with more or less in it.
pub fn island_count(dance: Dance, detail: Detail) -> usize {
    let standard = match dance {
        Dance::Calm => 3,
        Dance::Rolling | Dance::Substorm => 4,
    };
    match detail {
        Detail::Light => standard - 1,
        Detail::Standard => standard,
        Detail::Rich => standard + 1,
    }
}

/// The shader's `hash2`: a number in [0, 1) for a lattice point and a salt.
fn hash2(x: i32, y: i32, salt: u32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x27d4_eb2d) ^ (y as u32).wrapping_mul(0x1656_67b1);
    h = h
        .wrapping_add(salt.wrapping_mul(0x9E37_79B9))
        .wrapping_add(seed.wrapping_mul(0x85EB_CA6B));
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 13;
    (h >> 8) as f32 / 16_777_216.0
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Every island for one frame. Those past the dance's count for the detail
/// level (and all of them when the inputs are not finite) have `lum` 0.
pub fn islands(p: &SceneParams) -> [Island; MAX_ISLANDS] {
    let mut out = [Island::default(); MAX_ISLANDS];
    if !(p.time.is_finite() && p.intensity.is_finite()) {
        return out;
    }
    let count = island_count(p.dance, p.detail);
    for (i, o) in out.iter_mut().enumerate().take(count) {
        *o = island(i as i32, p);
    }
    out
}

fn island(i: i32, p: &SceneParams) -> Island {
    let t = p.time;
    let seed = p.seed;
    // A random number in [0, 1) for this island in its generation `n`.
    let rnd = |n: i32, k: i32| hash2(i * 16 + k, n, 811, seed);
    // Intensity above about 1.25 only brightens.
    let wav = 0.4 + 0.6 * p.intensity.clamp(0.0, 1.25);
    let mut life = 1.0; // how long a generation lasts
    let mut pace = 1.0; // how fast things move
    let mut level = 1.0; // brightness
    let mut fold = 1.0; // how rippled
    let mut streak = 0.75; // how rayed
    match p.dance {
        Dance::Calm => {
            // A few slow, smooth, faint islands.
            life = 1.8;
            pace = 0.4;
            level = 0.7;
            fold = 0.45;
            streak = 0.3;
        }
        Dance::Rolling => {}
        Dance::Substorm => {
            // Two faint islands idle through quiet spells; then a burst
            // rises fast and fades slowly, and the others flare up.
            let ph = (t / 55.0 + hash2(9 * 16, 0, 811, seed)).fract();
            let e = smoothstep(0.0, 0.1, ph) * (1.0 - smoothstep(0.3, 0.85, ph));
            life = 0.8;
            pace = 1.4;
            level = (if i < 2 { 0.35 } else { 0.0 }) + 1.2 * e;
            fold = 0.5 + 0.6 * e;
            streak = 0.35 + 0.65 * e;
        }
    }
    // Generations of different lengths, so the sky never repeats.
    let period = (31.0 + 11.0 * i as f32) * life;
    let cyc = t / period + rnd(0, 1) + 0.37 * i as f32;
    let n = cyc.floor() as i32;
    let age = cyc - cyc.floor();
    let env = smoothstep(0.0, 0.3, age) * (1.0 - smoothstep(0.6, 1.0, age));
    let kind = (i + n).rem_euclid(3);
    let dir = if rnd(n, 4) < 0.5 { 1.0 } else { -1.0 };

    // Each island starts in one of five strips of the sky, left to right;
    // the strip changes with every generation.
    let strip = ((i * 2 + n).rem_euclid(5) as f32 - 2.0 + (rnd(n, 2) - 0.5)) / 2.5;
    // (More of them nearly overhead than far off toward the horizon.)
    let zr = rnd(n, 3);
    let z = 1.4 + 3.0 * zr * zr.sqrt();
    let mut c = [strip * (0.5 + 0.85 * z), z];
    // Its heading, measured from square-on to the viewer (set below): an
    // island end-on to the viewer would be seen as a bare line.
    let mut heading = (rnd(n, 5) - 0.5) * 0.7;
    let mut len = 1.3 + 1.5 * rnd(n, 7);
    let mut bend = (rnd(n, 6) - 0.5) * 0.7 / len;
    let mut wid = 0.07 + 0.05 * rnd(n, 8);
    let mut lum = env * level * (0.55 + 0.45 * rnd(n, 9));
    let mut rays = streak;
    let mut amp = 0.16 * fold * wav;
    let mut vel = [(rnd(n, 10) - 0.5) * 0.02, (rnd(n, 11) - 0.5) * 0.02];
    match kind {
        0 => {
            // Sweeps across the sky.
            vel = [dir * (0.03 + 0.03 * rnd(n, 10)), (rnd(n, 11) - 0.5) * 0.02];
        }
        1 => {
            // Turns and curls up as it ages.
            heading += 0.5 * dir * (age - 0.5);
            bend = dir * mix(-0.1, 0.45, age) / len;
            amp *= 1.5;
        }
        _ => {
            // A broad, short patch that pulses where it is.
            len *= 0.55;
            wid *= 1.7;
            rays *= 0.4;
            amp *= 0.6;
            lum *= 0.62 + 0.38 * (t * (0.5 + 0.5 * rnd(n, 12)) + TAU * rnd(n, 13)).sin();
        }
    }
    let travel = pace * (age - 0.5) * period;
    c[0] += vel[0] * travel;
    c[1] += vel[1] * travel;
    heading -= c[0].atan2(c[1]);
    let rot = [heading.cos(), heading.sin()];
    let m = if bend > 0.0 { -1.0 } else { 1.0 };
    let la = TAU * rnd(n, 6) + 0.05 * t;
    let lilt_size = 0.25 + 0.3 * rnd(n, 7);
    Island {
        b: [rot[0] * c[0] + rot[1] * c[1], m * (rot[0] * c[1] - rot[1] * c[0])],
        rot,
        k: bend.abs(),
        m,
        // It lengthens as it brightens.
        len: len * (0.55 + 0.45 * smoothstep(0.0, 0.6, age)),
        wid,
        lum,
        amp,
        // Kept within a turn or so: the shader takes its sine.
        phase: (TAU * rnd(n, 14) + dir * t * 0.22 * pace).rem_euclid(TAU),
        rays,
        drift: 40.0 * rnd(n, 15) + dir * t * 0.2,
        lilt: [lilt_size * la.cos(), lilt_size * la.sin()],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{Horizon, Realism};

    fn params(dance: Dance, detail: Detail, time: f32, seed: u32) -> SceneParams {
        SceneParams {
            realism: Realism::Realistic,
            dance,
            detail,
            tree_shape: crate::scene::TreeShape::Natural,
            tree_light: crate::scene::TreeLight::Soft,
            time,
            seed,
            palette: [[0.0; 3]; 3],
            brightness: 1.0,
            intensity: 1.0,
            star_density: 0.5,
            horizon: Horizon::Pines,
            camera: [0.0, 0.0],
            pan: 0.0,
            near_from: 0.0,
            near_to: 0.0,
            near_fade: 0.0,
            window: 0.0,
            lights: 0.0,
            village: 0.0,
            bethlehem: 0.0,
            festival: crate::festivals::Look::NONE,
            meteor: None,
            bursts: [None; 3],
            snow: 0.0,
            fireflies: 0.0,
            halloween: 0.0,
            snowfall: 0.0,
            loop_clock: 0.0,
            moon: None,
            moon_look: crate::moon::MoonLook::PLAIN,
            ufo: None,
            flock: None,
            visitor: None,
            loon: None,
            planets: None,
            satellite: None,
            milky_way: None,
        }
    }

    const DANCES: [Dance; 3] = [Dance::Calm, Dance::Rolling, Dance::Substorm];

    #[test]
    fn counts_rise_with_detail_and_fit_the_shader() {
        for dance in DANCES {
            let n: Vec<usize> = Detail::ALL.iter().map(|&d| island_count(dance, d)).collect();
            assert!(n[0] >= 2 && n[0] < n[1] && n[1] < n[2] && n[2] <= MAX_ISLANDS, "{n:?}");
        }
        // A burst may not cost more than Rolling at the same level.
        for d in Detail::ALL {
            assert!(island_count(Dance::Substorm, d) <= island_count(Dance::Rolling, d));
        }
    }

    #[test]
    fn islands_past_the_count_are_away() {
        for dance in DANCES {
            for detail in Detail::ALL {
                let count = island_count(dance, detail);
                for step in 0..400 {
                    let all = islands(&params(dance, detail, step as f32 * 7.3, 3));
                    assert!(all[count..].iter().all(|o| o.lum == 0.0));
                }
            }
        }
    }

    #[test]
    fn a_lighter_level_draws_the_same_islands_but_fewer() {
        for dance in DANCES {
            for step in 0..200 {
                let t = step as f32 * 11.1;
                let rich = islands(&params(dance, Detail::Rich, t, 5));
                for detail in [Detail::Light, Detail::Standard] {
                    let some = islands(&params(dance, detail, t, 5));
                    let count = island_count(dance, detail);
                    assert_eq!(some[..count], rich[..count]);
                }
            }
        }
    }

    #[test]
    fn values_are_finite_and_in_range_over_a_day() {
        for dance in DANCES {
            for seed in [0, 1, 77, u32::MAX] {
                for step in 0..3000 {
                    let t = step as f32 * 28.79;
                    for o in islands(&params(dance, Detail::Rich, t, seed)) {
                        let all = o.packed();
                        assert!(all.iter().flatten().all(|v| v.is_finite()), "{o:?}");
                        assert!((0.0..=1.6).contains(&o.lum), "{o:?}");
                        assert!(o.k >= 0.0 && o.m.abs() == 1.0 || o.lum == 0.0, "{o:?}");
                        if o.lum > 0.0 {
                            assert!(o.len > 0.2 && o.len < 3.0 && o.wid > 0.05, "{o:?}");
                            let turn = o.rot[0] * o.rot[0] + o.rot[1] * o.rot[1];
                            assert!((turn - 1.0).abs() < 1e-4, "{o:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn islands_fade_in_and_out_without_steps() {
        // Brightness and place change smoothly from one frame to the next,
        // including across a rebirth (where the brightness is zero).
        for dance in DANCES {
            let mut before = islands(&params(dance, Detail::Rich, 0.0, 9));
            for step in 1..20_000 {
                let now = islands(&params(dance, Detail::Rich, step as f32 / 30.0, 9));
                for (a, b) in before.iter().zip(&now) {
                    assert!((a.lum - b.lum).abs() < 0.05, "{dance:?} step {step}: {a:?} {b:?}");
                }
                before = now;
            }
        }
    }

    #[test]
    fn something_is_usually_in_the_sky_and_it_changes() {
        for dance in DANCES {
            let lit = (0..500)
                .filter(|&s| {
                    islands(&params(dance, Detail::Standard, s as f32 * 9.7, 2))
                        .iter()
                        .any(|o| o.lum > 0.1)
                })
                .count();
            assert!(lit > 300, "{dance:?}: lit in only {lit} of 500 samples");
        }
        let a = islands(&params(Dance::Rolling, Detail::Standard, 100.0, 1));
        assert_ne!(a, islands(&params(Dance::Rolling, Detail::Standard, 100.0, 2)));
        assert_ne!(a, islands(&params(Dance::Rolling, Detail::Standard, 130.0, 1)));
        assert_eq!(a, islands(&params(Dance::Rolling, Detail::Standard, 100.0, 1)));
    }

    #[test]
    fn bad_inputs_give_an_empty_sky() {
        for t in [f32::NAN, f32::INFINITY] {
            let all = islands(&params(Dance::Rolling, Detail::Rich, t, 1));
            assert!(all.iter().all(|o| o.lum == 0.0));
        }
        let mut p = params(Dance::Rolling, Detail::Rich, 10.0, 1);
        p.intensity = f32::NAN;
        assert!(islands(&p).iter().all(|o| o.lum == 0.0));
    }
}
