//! The aurora renderer: draws a [`SceneParams`] frame into any colour target.
//!
//! The sky is drawn at `size * render_scale` into an offscreen texture, then
//! upscaled to the target with linear filtering. The land is not: its heights
//! are worked out once per target column, and the final pass draws it over the
//! upscaled sky at the target's own resolution, so the foreground stays crisp
//! however small the sky is rendered. Values that depend only on the column
//! are computed first, once per column. The same renderer serves the
//! full-screen saver, the `/p` preview and the settings preview.

pub mod islands;

use crate::fireworks;
use crate::scene::{Dance, Detail, Horizon, Realism, SceneParams, TreeLight, TreeShape};

const SHADER: &str = include_str!("aurora.wgsl");

/// Format of the reduced-resolution offscreen texture. It holds
/// gamma-encoded colour, so 8 bits per channel does not band badly.
const OFFSCREEN_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// Format of the per-column texture (target width x `COLUMN_ROWS`). Full
/// 32-bit floats, so the columns match what the scene pass would compute
/// itself.
const COLUMNS_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;

/// Rows of the per-column texture: 0 to 3 hold the sky's per-column values
/// (one texel per offscreen column), rows 4 and 5 the land's and rows 6 and 7
/// the near ground under its trees (one per target column): see `fs_columns`
/// in aurora.wgsl.
const COLUMN_ROWS: u32 = 8;

/// The land's band along the horizon is drawn as this many strips; the same
/// number as `LAND_STRIPS` in aurora.wgsl (a test checks).
const LAND_STRIPS: u32 = 32;

/// Mirrors `Uniforms` in aurora.wgsl (800 bytes, 16-byte aligned: the WGSL
/// array of islands starts on a 16-byte boundary, hence the padding).
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    palette: [[f32; 4]; 3],
    res: [f32; 2],
    camera: [f32; 2],
    time: f32,
    brightness: f32,
    intensity: f32,
    star_density: f32,
    seed: u32,
    horizon: u32,
    realism: u32,
    dance: u32,
    pan: f32,
    detail: u32,
    tree_shape: u32,
    tree_light: u32,
    near_from: f32,
    near_to: f32,
    near_fade: f32,
    window: f32,
    lights: f32,
    meteor_glow: f32,
    meteor_travel: f32,
    meteor_tail: f32,
    snow: f32,
    snowfall: f32,
    /// One target pixel in screen heights.
    target_px: f32,
    loop_clock: f32,
    fireflies: f32,
    halloween: f32,
    /// How brightly the Christmas village's second cabin shines; 0 for none.
    village: f32,
    /// How brightly the Star of Bethlehem shines; 0 for none.
    bethlehem: f32,
    /// The meteor's start (x, y) and heading (x, y).
    meteor_place: [f32; 4],
    /// The moon's place (x, y), radius and phase; radius 0 when there is none.
    moon_place: [f32; 4],
    /// The flock's height, heading, progress and wingspan, then (count, beat,
    /// owl, sleigh); count 0 when there is none.
    flock_place: [f32; 4],
    flock_more: [f32; 4],
    /// The visitor's kind (0 none, 1 fox, 2 deer, 3 rabbit, 4 turkey), x, heading and height,
    /// then (stride, 0, 0, 0).
    visitor_place: [f32; 4],
    visitor_more: [f32; 4],
    /// The loon's x, waterline, heading and length, then (sunk, ring x, ring
    /// age, 0); length 0 when there is none.
    loon_place: [f32; 4],
    loon_more: [f32; 4],
    /// Each planet's x, y, brightness and kind (1 to 4; 0 for none).
    planet_a: [f32; 4],
    planet_b: [f32; 4],
    /// The satellite, drawn as a third planet: x, y, glow and kind 5 (0 for
    /// none).
    planet_c: [f32; 4],
    /// The Milky Way: its direction (x, y), offset and strength (0 for none),
    /// then where along it is brightest.
    milky_a: [f32; 4],
    milky_b: [f32; 4],
    /// The day's festival: the lights' palette, the window's motif, how many
    /// candles of it are lit, and 0.
    festival: [f32; 4],
    /// The moon's tint (r, g, b) and the strength of a halo ring round it.
    moon_look: [f32; 4],
    /// A flying saucer: its place (x, y), how much it shows, 0.
    ufo: [f32; 4],
    /// What drifts by: (shape from 1, 0 for none; amount; rising; 0) and
    /// (colour r, g, b; 1 for a mix of festive colours).
    drift_a: [f32; 4],
    drift_b: [f32; 4],
    /// Each burst's (centre x, centre y, radius, age) and (colour, seed).
    /// The Star of Bethlehem's place (x, y), then 0, 0.
    star_place: [f32; 4],
    bursts: [[[f32; 4]; 2]; fireworks::LANES],
    islands: [[[f32; 4]; 4]; islands::MAX_ISLANDS],
}

/// The satellite's kind in the planet quads' shader (the planets are 1 to 4).
const SATELLITE_KIND: f32 = 5.0;

fn planet_uniform(p: crate::planets::Planet) -> [f32; 4] {
    [p.place[0], p.place[1], p.brightness, p.kind.id()]
}

impl Uniforms {
    fn new(p: &SceneParams, res: (u32, u32), target_height: u32) -> Self {
        let rgb = |c: [f32; 3]| [c[0], c[1], c[2], 0.0];
        // Occasions are a Realistic thing: Efficient gets none of them.
        let real = p.realism == Realism::Realistic;
        let meteor = p.meteor.filter(|_| real);
        let moon = p.moon.filter(|_| real);
        let flock = p.flock.filter(|_| real);
        let visitor = p.visitor.filter(|_| real);
        // (Only a lake has water for it.)
        let planets = p.planets.filter(|_| real);
        let satellite = p.satellite.filter(|s| real && s.glow > 0.0);
        let milky = p.milky_way.filter(|m| real && m.strength > 0.0);
        let loon = p.loon.filter(|_| real && p.horizon == Horizon::Lake);
        let drift = p.festival.drift.filter(|d| real && d.amount > 0.0);
        let ufo = p.ufo.filter(|_| real);
        Uniforms {
            palette: [rgb(p.palette[0]), rgb(p.palette[1]), rgb(p.palette[2])],
            res: [res.0 as f32, res.1 as f32],
            camera: p.camera,
            time: p.time,
            brightness: p.brightness,
            intensity: p.intensity,
            star_density: p.star_density,
            seed: p.seed,
            horizon: match p.horizon {
                Horizon::Pines => 0,
                Horizon::Mountains => 1,
                Horizon::Flat => 2,
                Horizon::Forest => 3,
                Horizon::Lake => 4,
            },
            realism: match p.realism {
                Realism::Efficient => 0,
                Realism::Realistic => 1,
            },
            dance: match p.dance {
                Dance::Calm => 0,
                Dance::Rolling => 1,
                Dance::Substorm => 2,
            },
            pan: p.pan,
            detail: match p.detail {
                Detail::Light => 0,
                Detail::Standard => 1,
                Detail::Rich => 2,
            },
            tree_shape: match p.tree_shape {
                TreeShape::Simple => 0,
                TreeShape::Natural => 1,
            },
            tree_light: match p.tree_light {
                TreeLight::Off => 0,
                TreeLight::Soft => 1,
                TreeLight::Rich => 2,
            },
            near_from: p.near_from,
            near_to: p.near_to,
            near_fade: p.near_fade,
            window: if real { p.window } else { 0.0 },
            lights: if real { p.lights } else { 0.0 },
            meteor_glow: meteor.map_or(0.0, |m| m.glow),
            meteor_travel: meteor.map_or(0.0, |m| m.travel),
            meteor_tail: meteor.map_or(0.0, |m| m.tail),
            snow: if real { p.snow } else { 0.0 },
            snowfall: if real { p.snowfall } else { 0.0 },
            target_px: 1.0 / target_height.max(1) as f32,
            loop_clock: p.loop_clock,
            // (The snowfield is snow all year: none there.)
            fireflies: if real && p.horizon != Horizon::Flat { p.fireflies } else { 0.0 },
            halloween: if real { p.halloween } else { 0.0 },
            // (The village stands where the first cabin does, in the shader.)
            village: if real { p.village } else { 0.0 },
            bethlehem: if real { p.bethlehem } else { 0.0 },
            meteor_place: meteor.map_or([0.0; 4], |m| [m.start[0], m.start[1], m.dir[0], m.dir[1]]),
            moon_place: moon.map_or([0.0; 4], |m| [m.place[0], m.place[1], m.radius * p.moon_look.scale, m.phase]),
            moon_look: [p.moon_look.tint[0], p.moon_look.tint[1], p.moon_look.tint[2], p.moon_look.ring],
            flock_place: flock.map_or([0.0; 4], |f| [f.y, f.dir, f.progress, f.size]),
            visitor_place: visitor.map_or([0.0; 4], |v| {
                let kind = match v.beast {
                    crate::wildlife::Beast::Fox => 1.0,
                    crate::wildlife::Beast::Deer => 2.0,
                    crate::wildlife::Beast::Rabbit => 3.0,
                    crate::wildlife::Beast::Turkey => 4.0,
                };
                [kind, v.x, v.dir, v.size]
            }),
            visitor_more: visitor.map_or([0.0; 4], |v| [v.gait, 0.0, 0.0, 0.0]),
            loon_place: loon.map_or([0.0; 4], |l| [l.x, l.y, l.dir, l.size]),
            loon_more: loon.map_or([0.0; 4], |l| [l.sunk, l.ring_x, l.ring, 0.0]),
            planet_a: planets.map_or([0.0; 4], |ps| planet_uniform(ps[0])),
            planet_b: planets.map_or([0.0; 4], |ps| planet_uniform(ps[1])),
            planet_c: satellite.map_or([0.0; 4], |s| [s.place[0], s.place[1], s.glow, SATELLITE_KIND]),
            milky_a: milky.map_or([0.0; 4], |m| [m.dir[0], m.dir[1], m.offset, m.strength]),
            milky_b: milky.map_or([0.0; 4], |m| [m.core, 0.0, 0.0, 0.0]),
            ufo: ufo.map_or([0.0; 4], |u| [u.place[0], u.place[1], u.glow, 0.0]),
            drift_a: drift.map_or([0.0; 4], |d| [d.shape.id(), d.amount, f32::from(d.rising), 0.0]),
            drift_b: drift.map_or([0.0; 4], |d| {
                let c = d.colour.unwrap_or([1.0; 3]);
                [c[0], c[1], c[2], f32::from(d.colour.is_none())]
            }),
            festival: if real {
                [p.festival.palette.id(), p.festival.motif.id(), f32::from(p.festival.count), 0.0]
            } else {
                [0.0; 4]
            },
            flock_more: flock.map_or([0.0; 4], |f| {
                [f.count.min(crate::wildlife::MAX_GEESE) as f32, f.beat, f32::from(f.owl), f32::from(f.sleigh)]
            }),
            star_place: if real && p.bethlehem > 0.0 {
                let at = crate::planets::star_place(p.seed);
                [at[0], at[1], 0.0, 0.0]
            } else {
                [0.0; 4]
            },
            bursts: p.bursts.map(|b| match b.filter(|_| real) {
                Some(b) => [
                    [b.center[0], b.center[1], b.radius, b.age],
                    [b.color[0], b.color[1], b.color[2], b.seed],
                ],
                None => [[0.0; 4]; 2],
            }),
            // Efficient draws no islands: leave them all away.
            islands: match p.realism {
                Realism::Efficient => [[[0.0; 4]; 4]; islands::MAX_ISLANDS],
                Realism::Realistic => islands::islands(p).map(|o| o.packed()),
            },
        }
    }
}

struct Offscreen {
    /// The offscreen size and the target's width (the columns' width).
    size: ((u32, u32), u32),
    view: wgpu::TextureView,
    columns_view: wgpu::TextureView,
    aurora_bind_group: wgpu::BindGroup,
    blit_bind_group: wgpu::BindGroup,
}

pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    uniform_buffer: wgpu::Buffer,
    columns_pipeline: wgpu::RenderPipeline,
    columns_bind_group: wgpu::BindGroup,
    aurora_pipeline: wgpu::RenderPipeline,
    aurora_layout: wgpu::BindGroupLayout,
    blit_pipeline: wgpu::RenderPipeline,
    land_blit_pipeline: wgpu::RenderPipeline,
    /// Draws the shooting star over the finished picture.
    meteor_pipeline: wgpu::RenderPipeline,
    moon_pipeline: wgpu::RenderPipeline,
    planet_pipeline: wgpu::RenderPipeline,
    star_pipeline: wgpu::RenderPipeline,
    milky_pipeline: wgpu::RenderPipeline,
    /// Draws the firework bursts over it too.
    burst_pipeline: wgpu::RenderPipeline,
    /// Draws the falling snow in front of everything.
    flake_pipeline: wgpu::RenderPipeline,
    drift_pipeline: wgpu::RenderPipeline,
    ufo_pipeline: wgpu::RenderPipeline,
    /// Draws the fireflies over the land.
    firefly_pipeline: wgpu::RenderPipeline,
    /// Draw Halloween's pumpkins and bats over the picture.
    pumpkin_pipeline: wgpu::RenderPipeline,
    bat_pipeline: wgpu::RenderPipeline,
    goose_pipeline: wgpu::RenderPipeline,
    visitor_pipeline: wgpu::RenderPipeline,
    loon_pipeline: wgpu::RenderPipeline,
    blit_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    offscreen: Option<Offscreen>,
}

impl Renderer {
    /// Build the pipelines. `target_format` is the format of the views later
    /// passed to [`Renderer::render`], typically a surface format.
    ///
    /// The offscreen texture holds gamma-encoded 8-bit values, and the blit
    /// writes them out as-is (or decoded, for `*Srgb` formats). So only 8-bit
    /// UNORM or UNORM-sRGB colour targets (`Rgba8Unorm`, `Bgra8UnormSrgb`
    /// and so on) give correct colour; float or 10-bit targets are not
    /// supported.
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target_format: wgpu::TextureFormat,
    ) -> Renderer {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("aurora.wgsl"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });

        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("aurora uniforms"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let uniform_entry = wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let columns_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("columns bind group layout"),
            entries: &[uniform_entry],
        });
        let columns_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("columns bind group"),
            layout: &columns_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            }],
        });
        let aurora_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("aurora bind group layout"),
            entries: &[
                uniform_entry,
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });

        let blit_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("blit bind group layout"),
            entries: &[
                // The band's vertex shader reads the horizon from it too.
                wgpu::BindGroupLayoutEntry {
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ..uniform_entry
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let columns_pipeline = fullscreen_pipeline(
            device,
            &module,
            &columns_layout,
            "vs_fullscreen",
            "fs_columns",
            COLUMNS_FORMAT,
            None,
            "columns pipeline",
        );
        let aurora_pipeline = fullscreen_pipeline(
            device,
            &module,
            &aurora_layout,
            "vs_fullscreen",
            "fs_aurora",
            OFFSCREEN_FORMAT,
            None,
            "aurora pipeline",
        );
        // An sRGB target encodes on write; the offscreen texture is already
        // encoded, so that variant decodes before writing.
        let srgb = target_format.is_srgb();
        let blit_entry = if srgb { "fs_blit_srgb" } else { "fs_blit" };
        let land_vertex = if srgb { "vs_land_srgb" } else { "vs_land" };
        let land_entry = if srgb { "fs_land_blit_srgb" } else { "fs_land_blit" };
        let meteor_entry = if srgb { "fs_meteor_srgb" } else { "fs_meteor" };
        let moon_entry = if srgb { "fs_moon_srgb" } else { "fs_moon" };
        let burst_entry = if srgb { "fs_burst_srgb" } else { "fs_burst" };
        let flake_entry = if srgb { "fs_flake_srgb" } else { "fs_flake" };
        let firefly_entry = if srgb { "fs_firefly_srgb" } else { "fs_firefly" };
        let pumpkin_entry = if srgb { "fs_pumpkin_srgb" } else { "fs_pumpkin" };
        let bat_entry = if srgb { "fs_bat_srgb" } else { "fs_bat" };
        let goose_entry = if srgb { "fs_goose_srgb" } else { "fs_goose" };
        let visitor_entry = if srgb { "fs_visitor_srgb" } else { "fs_visitor" };
        let loon_entry = if srgb { "fs_loon_srgb" } else { "fs_loon" };
        // The upscale draws the sky's part of the picture; a second draw lays
        // the land over its band along the horizon at the target's resolution.
        let blit_pipeline = fullscreen_pipeline(
            device,
            &module,
            &blit_layout,
            "vs_sky",
            blit_entry,
            target_format,
            None,
            "blit pipeline",
        );
        let land_blit_pipeline = fullscreen_pipeline(
            device,
            &module,
            &blit_layout,
            land_vertex,
            land_entry,
            target_format,
            None,
            "land blit pipeline",
        );

        // Laid over the picture as light is: it brightens and never passes white.
        let screen = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::OneMinusSrc,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Zero,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        };
        // The moon's disc is laid over the picture and hides what is behind
        // it; its halo adds light (a pixel's alpha is how much it hides).
        let over = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: screen.alpha,
        };
        let moon_pipeline = fullscreen_pipeline(
            device,
            &module,
            &blit_layout,
            "vs_moon",
            moon_entry,
            target_format,
            Some(over),
            "moon pipeline",
        );
        // The Milky Way is laid over the sky in the reduced-resolution
        // texture, as light, so the land covers it and it costs by the sky's
        // pixels, not the screen's.
        let milky_pipeline = fullscreen_pipeline(
            device,
            &module,
            &aurora_layout,
            "vs_fullscreen",
            "fs_milky",
            OFFSCREEN_FORMAT,
            Some(screen),
            "milky way pipeline",
        );
        let planet_entry = if srgb { "fs_planet_srgb" } else { "fs_planet" };
        let planet_pipeline = fullscreen_pipeline(
            device,
            &module,
            &blit_layout,
            "vs_planet",
            planet_entry,
            target_format,
            Some(screen),
            "planet pipeline",
        );
        let star_entry = if srgb { "fs_star_srgb" } else { "fs_star" };
        let star_pipeline = fullscreen_pipeline(
            device,
            &module,
            &blit_layout,
            "vs_star",
            star_entry,
            target_format,
            Some(screen),
            "star of bethlehem pipeline",
        );
        let meteor_pipeline = fullscreen_pipeline(
            device,
            &module,
            &blit_layout,
            "vs_meteor",
            meteor_entry,
            target_format,
            Some(screen),
            "meteor pipeline",
        );
        let burst_pipeline = fullscreen_pipeline(
            device,
            &module,
            &blit_layout,
            "vs_burst",
            burst_entry,
            target_format,
            Some(screen),
            "burst pipeline",
        );
        let flake_pipeline = fullscreen_pipeline(
            device,
            &module,
            &blit_layout,
            "vs_flake",
            flake_entry,
            target_format,
            Some(screen),
            "flake pipeline",
        );
        let drift_entry = if srgb { "fs_drift_srgb" } else { "fs_drift" };
        let drift_pipeline = fullscreen_pipeline(
            device,
            &module,
            &blit_layout,
            "vs_drift",
            drift_entry,
            target_format,
            Some(screen),
            "drift pipeline",
        );
        let ufo_entry = if srgb { "fs_ufo_srgb" } else { "fs_ufo" };
        let ufo_pipeline = fullscreen_pipeline(
            device,
            &module,
            &blit_layout,
            "vs_ufo",
            ufo_entry,
            target_format,
            Some(screen),
            "ufo pipeline",
        );
        let firefly_pipeline = fullscreen_pipeline(
            device,
            &module,
            &blit_layout,
            "vs_firefly",
            firefly_entry,
            target_format,
            Some(screen),
            "firefly pipeline",
        );
        // Solid things, not light: they cover what is behind them.
        let [pumpkin_pipeline, bat_pipeline, goose_pipeline, visitor_pipeline, loon_pipeline] = [
            ("vs_pumpkin", pumpkin_entry, "pumpkin pipeline"),
            ("vs_bat", bat_entry, "bat pipeline"),
            ("vs_goose", goose_entry, "goose pipeline"),
            ("vs_visitor", visitor_entry, "visitor pipeline"),
            ("vs_loon", loon_entry, "loon pipeline"),
        ]
        .map(|(vertex, fragment, label)| {
            fullscreen_pipeline(
                device,
                &module,
                &blit_layout,
                vertex,
                fragment,
                target_format,
                Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                label,
            )
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("upscale sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        Renderer {
            device: device.clone(),
            queue: queue.clone(),
            uniform_buffer,
            columns_pipeline,
            columns_bind_group,
            aurora_pipeline,
            aurora_layout,
            blit_pipeline,
            land_blit_pipeline,
            meteor_pipeline,
            moon_pipeline,
            planet_pipeline,
            star_pipeline,
            milky_pipeline,
            burst_pipeline,
            flake_pipeline,
            drift_pipeline,
            ufo_pipeline,
            firefly_pipeline,
            pumpkin_pipeline,
            bat_pipeline,
            goose_pipeline,
            visitor_pipeline,
            loon_pipeline,
            blit_layout,
            sampler,
            offscreen: None,
        }
    }

    /// Record one frame into `encoder`, drawing to `target` (of `size` pixels).
    ///
    /// The uniforms are written through the queue, so they take effect at the
    /// next submit: submit each frame before rendering another with this
    /// renderer.
    pub fn render(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        size: (u32, u32),
        render_scale: f32,
        params: &SceneParams,
    ) {
        let scale = if render_scale.is_finite() { render_scale.clamp(0.05, 1.0) } else { 1.0 };
        // At least 1x1 (a zero-sized texture is invalid) and at most the
        // device's texture limit (an oversized one is a validation error).
        let max_dim = self.device.limits().max_texture_dimension_2d;
        let dim = |n: u32| ((n as f32 * scale).round() as u32).clamp(1, max_dim);
        let scaled = (dim(size.0), dim(size.1));
        self.ensure_offscreen(scaled, size.0.clamp(1, max_dim));
        let offscreen = self.offscreen.as_ref().expect("offscreen ensured above");

        let uniforms = Uniforms::new(params, scaled, size.1);
        self.queue.write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(&uniforms));

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("columns pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &offscreen.columns_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.columns_pipeline);
            pass.set_bind_group(0, &self.columns_bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("aurora pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &offscreen.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.aurora_pipeline);
            pass.set_bind_group(0, &offscreen.aurora_bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        if uniforms.milky_a[3] > 0.0 {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("milky way pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &offscreen.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.milky_pipeline);
            pass.set_bind_group(0, &offscreen.aurora_bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("upscale and land pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &offscreen.blit_bind_group, &[]);
            pass.set_pipeline(&self.blit_pipeline);
            pass.draw(0..6, 0..1);
            pass.set_pipeline(&self.land_blit_pipeline);
            pass.draw(0..6 * LAND_STRIPS, 0..1);
            if uniforms.planet_a[3] > 0.0 || uniforms.planet_c[3] > 0.0 {
                // Two planets and the satellite, a quad each (an absent one
                // has no size).
                pass.set_pipeline(&self.planet_pipeline);
                pass.draw(0..18, 0..1);
            }
            if uniforms.bethlehem > 0.0 {
                pass.set_pipeline(&self.star_pipeline);
                pass.draw(0..6, 0..1);
            }
            if uniforms.moon_place[2] > 0.0 {
                pass.set_pipeline(&self.moon_pipeline);
                pass.draw(0..6, 0..1);
            }
            if uniforms.loon_place[3] > 0.0 {
                pass.set_pipeline(&self.loon_pipeline);
                pass.draw(0..6, 0..1);
            }
            if uniforms.visitor_place[0] > 0.0 {
                // One copy on the ground it stands on and one on the ground
                // the foreground is fading to (see vs_visitor).
                pass.set_pipeline(&self.visitor_pipeline);
                pass.draw(0..12, 0..1);
            }
            if uniforms.flock_more[0] > 0.0 {
                pass.set_pipeline(&self.goose_pipeline);
                pass.draw(0..6 * uniforms.flock_more[0] as u32, 0..1);
            }
            if uniforms.meteor_glow > 0.0 {
                pass.set_pipeline(&self.meteor_pipeline);
                pass.draw(0..6, 0..1);
            }
            if uniforms.bursts.iter().any(|b| b[0][2] > 0.0) {
                pass.set_pipeline(&self.burst_pipeline);
                pass.draw(0..6 * fireworks::LANES as u32, 0..1);
            }
            if uniforms.snowfall > 0.0 {
                pass.set_pipeline(&self.flake_pipeline);
                pass.draw(0..6 * crowd(FLAKES, size), 0..1);
            }
            if uniforms.ufo[2] > 0.0 {
                pass.set_pipeline(&self.ufo_pipeline);
                pass.draw(0..6, 0..1);
            }
            if uniforms.drift_a[0] > 0.0 {
                pass.set_pipeline(&self.drift_pipeline);
                pass.draw(0..6 * crowd(DRIFTS, size), 0..1);
            }
            if uniforms.halloween > 0.0 {
                // Pumpkins sit by the cabin, so only when it is out.
                if uniforms.window > 0.0 {
                    pass.set_pipeline(&self.pumpkin_pipeline);
                    pass.draw(0..6 * 2 * PUMPKINS, 0..1);
                }
                pass.set_pipeline(&self.bat_pipeline);
                pass.draw(0..6 * BATS, 0..1);
            }
            if uniforms.fireflies > 0.0 {
                pass.set_pipeline(&self.firefly_pipeline);
                pass.draw(0..6 * crowd(FIREFLIES, size), 0..1);
            }
        }
    }

    /// (Re)create the offscreen textures only when the size changes. `size`
    /// is the offscreen size and `land_width` the target's width, which the
    /// per-column texture is as wide as (the offscreen one is never wider).
    fn ensure_offscreen(&mut self, size: (u32, u32), land_width: u32) {
        let key = (size, land_width);
        if self.offscreen.as_ref().map(|o| o.size) != Some(key) {
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("aurora offscreen"),
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: OFFSCREEN_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let columns = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("aurora columns"),
                size: wgpu::Extent3d {
                    width: land_width.max(size.0),
                    height: COLUMN_ROWS,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: COLUMNS_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let columns_view = columns.create_view(&wgpu::TextureViewDescriptor::default());
            let aurora_bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("aurora bind group"),
                layout: &self.aurora_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.uniform_buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(&columns_view),
                    },
                ],
            });
            let blit_bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("blit bind group"),
                layout: &self.blit_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.uniform_buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::TextureView(&columns_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
            self.offscreen = Some(Offscreen {
                size: key,
                view,
                columns_view,
                aurora_bind_group,
                blit_bind_group,
            });
        }
    }
}

/// How many snowflakes, and how many fireflies, a 16:9 screen of 720 rows or
/// more has.
const FLAKES: f32 = 220.0;
/// How many pumpkins and bats Halloween has (aurora.wgsl must agree; each
/// pumpkin has a second quad for the stretch the foreground is fading to).
const PUMPKINS: u32 = 7;
const BATS: u32 = 5;
const FIREFLIES: f32 = 24.0;
/// How many hearts, lanterns, leaves and the like drift by at most.
const DRIFTS: f32 = 44.0;

/// How many of `per_screen` small things a screen has: the same crowd for its
/// shape, fewer on a small one.
fn crowd(per_screen: f32, (w, h): (u32, u32)) -> u32 {
    let aspect = w.max(1) as f32 / h.max(1) as f32;
    let small = (h as f32 / 720.0).clamp(0.25, 1.0);
    (per_screen * aspect / (16.0 / 9.0) * small).round() as u32
}

fn fullscreen_pipeline(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    bind_group_layout: &wgpu::BindGroupLayout,
    vertex_entry: &str,
    fragment_entry: &str,
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
    label: &str,
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: &[Some(bind_group_layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(vertex_entry),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(fragment_entry),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn land_strip_count_matches_the_shader() {
        let declared = format!("const LAND_STRIPS: u32 = {LAND_STRIPS}u;");
        assert!(SHADER.contains(&declared), "aurora.wgsl must declare `{declared}`");
    }

    #[test]
    fn island_count_matches_the_shader() {
        let n = crate::render::islands::MAX_ISLANDS;
        let array = format!("islands: array<IslandData, {n}>");
        let looped = format!("const ISLANDS: i32 = {n};");
        assert!(SHADER.contains(&array), "aurora.wgsl must declare `{array}`");
        assert!(SHADER.contains(&looped), "aurora.wgsl must declare `{looped}`");
    }

    #[test]
    fn uniform_block_size_matches_the_shader() {
        let size = std::mem::size_of::<Uniforms>();
        assert_eq!(size, 896);
        assert_eq!(size % 16, 0);
    }
}
