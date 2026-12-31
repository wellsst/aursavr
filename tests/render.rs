//! Headless render tests for the aurora renderer.
//!
//! These need a GPU adapter. If none is available (for example on a CI box
//! with no GPU and no software fallback), each test prints a skip message and
//! passes, unless `AURSAVR_REQUIRE_GPU=1` is set, which makes that a failure.
//! `WGPU_BACKEND` picks the backend, as it does for the saver.

use aursavr::render::Renderer;
use aursavr::scene::{Horizon, SceneParams};

const W: u32 = 256;
const H: u32 = 144;
const SCALE: f32 = 0.5;

fn params(seed: u32, horizon: Horizon) -> SceneParams {
    SceneParams {
        realism: aursavr::scene::Realism::Efficient,
        dance: aursavr::scene::Dance::Rolling,
        detail: aursavr::scene::Detail::Standard,
        tree_shape: aursavr::scene::TreeShape::Natural,
        tree_light: aursavr::scene::TreeLight::Soft,
        time: 12.5,
        seed,
        palette: [[0.9, 0.2, 0.6], [0.15, 1.0, 0.45], [0.55, 0.2, 0.9]],
        brightness: 1.0,
        intensity: 0.7,
        star_density: 0.5,
        horizon,
        camera: [0.0, 0.0],
        pan: 0.0,
        near_from: 0.0,
        near_to: 0.0,
        near_fade: 0.0,
        window: 0.0,
        lights: 0.0,
        village: 0.0,
        bethlehem: 0.0,
        festival: aursavr::festivals::Look::NONE,
        meteor: None,
        bursts: [None; 3],
        snow: 0.0,
        fireflies: 0.0,
        halloween: 0.0,
        snowfall: 0.0,
        loop_clock: 0.0,
        moon: None,
        moon_look: aursavr::moon::MoonLook::PLAIN,
        ufo: None,
        flock: None,
        visitor: None,
        loon: None,
        planets: None,
        satellite: None,
        milky_way: None,
    }
}

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
}

/// True when `AURSAVR_REQUIRE_GPU` is set (and not `0`): a missing adapter or
/// device then fails the test instead of skipping it, so a CI run on a
/// machine without a GPU cannot pass while checking nothing.
fn gpu_required() -> bool {
    std::env::var_os("AURSAVR_REQUIRE_GPU").is_some_and(|v| !v.is_empty() && v != "0")
}

/// The GPU for a test, or `None` to skip it. `WGPU_BACKEND` is honoured.
fn gpu() -> Option<Gpu> {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        ..Default::default()
    }))
    .or_else(|_| {
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            force_fallback_adapter: true,
            ..Default::default()
        }))
    });
    let adapter = match adapter {
        Ok(a) => a,
        Err(e) => {
            assert!(!gpu_required(), "AURSAVR_REQUIRE_GPU is set but no wgpu adapter is available: {e}");
            eprintln!("SKIP: no wgpu adapter available ({e}); render tests not run");
            return None;
        }
    };
    let info = adapter.get_info();
    eprintln!("render test adapter: {} ({:?})", info.name, info.backend);
    let device = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("aursavr test device"),
        required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
        ..Default::default()
    }));
    match device {
        Ok((device, queue)) => Some(Gpu { device, queue }),
        Err(e) => {
            assert!(!gpu_required(), "AURSAVR_REQUIRE_GPU is set but request_device failed: {e}");
            eprintln!("SKIP: request_device failed ({e}); render tests not run");
            None
        }
    }
}

/// Render one frame at W x H into an Rgba8Unorm texture and return tightly
/// packed RGBA bytes.
fn render(gpu: &Gpu, renderer: &mut Renderer, p: &SceneParams) -> Vec<u8> {
    render_as(gpu, renderer, p, wgpu::TextureFormat::Rgba8Unorm)
}

/// As [`render`], into a 4-byte-per-pixel texture of `format`.
fn render_as(
    gpu: &Gpu,
    renderer: &mut Renderer,
    p: &SceneParams,
    format: wgpu::TextureFormat,
) -> Vec<u8> {
    render_target(gpu, renderer, p, format, (W, H), (W, H), SCALE)
}

/// Render into a `target` sized texture, passing `render_size` and `scale`
/// to the renderer (they may disagree with the target, to probe edge cases).
fn render_target(
    gpu: &Gpu,
    renderer: &mut Renderer,
    p: &SceneParams,
    format: wgpu::TextureFormat,
    target: (u32, u32),
    render_size: (u32, u32),
    scale: f32,
) -> Vec<u8> {
    let (w, h) = target;
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("test target"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());

    let unpadded = w * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded = unpadded.div_ceil(align) * align;
    let readback = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: (padded * h) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("test") });
    renderer.render(&mut encoder, &view, render_size, scale, p);
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(h),
            },
        },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    gpu.queue.submit([encoder.finish()]);

    readback.map_async(wgpu::MapMode::Read, .., |r| r.expect("map failed"));
    gpu.device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll failed");
    let mut out = Vec::with_capacity((unpadded * h) as usize);
    {
        let data = readback.get_mapped_range(..).expect("mapped range");
        for row in 0..h {
            let start = (row * padded) as usize;
            out.extend_from_slice(&data[start..start + unpadded as usize]);
        }
    }
    readback.unmap();
    out
}

fn luma(px: &[u8]) -> u32 {
    px[0] as u32 + px[1] as u32 + px[2] as u32
}

#[test]
fn renders_deterministic_varied_aurora_with_horizon() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);

    let pines = params(1, Horizon::Pines);
    let a = render(&gpu, &mut renderer, &pines);
    assert_eq!(a.len(), (W * H * 4) as usize);

    // (a) the image is not a flat fill.
    let first = &a[0..4];
    assert!(a.chunks(4).any(|px| px != first), "all pixels are identical");

    // (b) same params give identical bytes.
    let b = render(&gpu, &mut renderer, &pines);
    assert!(a == b, "same params rendered different bytes");

    // (c) a different seed gives different bytes.
    let c = render(&gpu, &mut renderer, &params(2, Horizon::Pines));
    assert!(a != c, "different seed rendered identical bytes");

    // (d) bottom row (silhouette) is darker than the brightest sky pixel.
    let row = (W * 4) as usize;
    let bottom_max = a[row * (H as usize - 1)..].chunks(4).map(luma).max().unwrap();
    let sky_max = a[..row * (H as usize / 2)].chunks(4).map(luma).max().unwrap();
    eprintln!("bottom row max luma {bottom_max}, brightest sky luma {sky_max}");
    assert!(bottom_max < sky_max, "bottom row not darker than sky");

    // (e) Flat horizon differs from Pines.
    let flat = render(&gpu, &mut renderer, &params(1, Horizon::Flat));
    assert!(a != flat, "Flat horizon rendered identical to Pines");

    eprintln!("render test ran: {} bytes per frame checked", a.len());
}

/// Every horizon, in both modes: renders without a validation error, is
/// deterministic, differs from every other horizon, and is never pure black
/// along the bottom row.
#[test]
fn every_horizon_renders_deterministic_and_distinct() {
    use aursavr::scene::Realism;
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let scope = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
    for realism in [Realism::Efficient, Realism::Realistic] {
        let shot = |h| SceneParams { realism, ..params(3, h) };
        let mut frames: Vec<(Horizon, Vec<u8>)> = Vec::new();
        for h in Horizon::ALL {
            let a = render(&gpu, &mut renderer, &shot(h));
            assert!(a == render(&gpu, &mut renderer, &shot(h)), "{realism:?} {h:?}: not deterministic");
            let row = (W * 4) as usize;
            let bottom = &a[row * (H as usize - 1)..];
            assert!(
                bottom.chunks(4).all(|px| luma(px) > 0),
                "{realism:?} {h:?}: pure black land"
            );
            // The land differs, not just the sky: compare the bottom third.
            let land = a[row * (H as usize * 2 / 3)..].to_vec();
            for (other, seen) in &frames {
                assert!(&land != seen, "{realism:?}: {h:?} looks like {other:?}");
            }
            frames.push((h, land));
        }
    }
    let error = pollster::block_on(scope.pop());
    assert!(error.is_none(), "wgpu validation error: {error:?}");
}

/// The Realistic mode: deterministic, not a flat fill, darker land than sky,
/// and each dance style draws a different sky.
#[test]
fn realistic_renders_deterministic_and_each_dance_differs() {
    use aursavr::scene::{Dance, Realism};
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let real = |dance| SceneParams {
        realism: Realism::Realistic,
        dance,
        time: 40_000.5,
        ..params(1, Horizon::Pines)
    };

    let rolling = render(&gpu, &mut renderer, &real(Dance::Rolling));
    let first = &rolling[0..4];
    assert!(rolling.chunks(4).any(|px| px != first), "all pixels are identical");
    assert!(rolling == render(&gpu, &mut renderer, &real(Dance::Rolling)), "not deterministic");

    let calm = render(&gpu, &mut renderer, &real(Dance::Calm));
    let substorm = render(&gpu, &mut renderer, &real(Dance::Substorm));
    assert!(rolling != calm && rolling != substorm && calm != substorm, "dances look alike");

    // The Efficient renderer ignores the dance.
    let eff = |dance| SceneParams { dance, ..params(1, Horizon::Pines) };
    assert!(
        render(&gpu, &mut renderer, &eff(Dance::Calm))
            == render(&gpu, &mut renderer, &eff(Dance::Substorm)),
        "Efficient output depends on the dance"
    );

    let row = (W * 4) as usize;
    let bottom_max = rolling[row * (H as usize - 1)..].chunks(4).map(luma).max().unwrap();
    let sky_max = rolling[..row * (H as usize / 2)].chunks(4).map(luma).max().unwrap();
    assert!(bottom_max < sky_max, "bottom row not darker than sky");
}

/// The Realistic detail levels: each renders, is deterministic, and draws a
/// different sky from the others (but not a wildly different one); the
/// Efficient renderer ignores the level.
#[test]
fn detail_levels_render_deterministic_and_differ() {
    use aursavr::scene::{Detail, Realism};
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let scope = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
    let mean = |px: &[u8]| px.chunks(4).map(|c| luma(c) as f64).sum::<f64>() / (px.len() / 4) as f64;
    // Some moments have little in the sky; the levels must differ at most.
    let mut all_differ = 0;
    let times = [40_000.5, 133.0, 977.0, 2_500.0];
    for time in times {
        let real = |detail| SceneParams {
            realism: Realism::Realistic,
            detail,
            time,
            ..params(1, Horizon::Pines)
        };
        let shots: Vec<Vec<u8>> =
            Detail::ALL.iter().map(|&d| render(&gpu, &mut renderer, &real(d))).collect();
        for (shot, &d) in shots.iter().zip(&Detail::ALL) {
            assert!(shot.chunks(4).any(|px| px != &shot[0..4]), "{d:?} is a flat fill");
            assert!(*shot == render(&gpu, &mut renderer, &real(d)), "{d:?} not deterministic");
        }
        if shots[0] != shots[1] && shots[1] != shots[2] && shots[0] != shots[2] {
            all_differ += 1;
        }
        // Same scene, more or less of it: overall brightness stays close.
        let (lo, hi) = (mean(&shots[0]), mean(&shots[2]));
        assert!((hi - lo).abs() < 0.5 * hi.max(lo), "light {lo:.1} vs rich {hi:.1} at t={time}");
    }
    assert!(all_differ >= 3, "levels look alike at {} of {} times", times.len() - all_differ, times.len());

    let eff = |detail| SceneParams { detail, ..params(1, Horizon::Pines) };
    assert!(
        render(&gpu, &mut renderer, &eff(Detail::Light))
            == render(&gpu, &mut renderer, &eff(Detail::Rich)),
        "Efficient output depends on the detail level"
    );
    let error = pollster::block_on(scope.pop());
    assert!(error.is_none(), "wgpu validation error: {error:?}");
}

/// Panning along the landscape moves the land, the nearer layers further,
/// and leaves the Efficient sky alone.
#[test]
fn pan_shifts_the_land_and_not_the_sky() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let row = (W * 4) as usize;
    for h in Horizon::ALL {
        let mut shot = |pan| render(&gpu, &mut renderer, &SceneParams { pan, ..params(4, h) });
        let (still, moved) = (shot(0.0), shot(0.4));
        // The top 60% of the picture is above every landscape.
        let sky = row * (H as usize * 6 / 10);
        assert!(still[..sky] == moved[..sky], "{h:?}: the pan changed the sky");
        assert!(still[sky..] != moved[sky..], "{h:?}: the pan left the land alone");
        assert!(moved == shot(0.4), "{h:?}: not deterministic");
    }
}

/// Surfaces are usually Bgra8UnormSrgb: check that path builds, renders, and
/// comes out about as bright as the Unorm path (the blit decodes before the
/// hardware re-encodes).
#[test]
fn renders_to_srgb_bgra_target() {
    let Some(gpu) = gpu() else { return };
    let p = params(1, Horizon::Pines);
    let mut unorm = Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let reference = render(&gpu, &mut unorm, &p);

    let format = wgpu::TextureFormat::Bgra8UnormSrgb;
    let mut srgb = Renderer::new(&gpu.device, &gpu.queue, format);
    let bgra = render_as(&gpu, &mut srgb, &p, format);

    let first = &bgra[0..4];
    assert!(bgra.chunks(4).any(|px| px != first), "sRGB render is a flat fill");
    let max_ref = reference.chunks(4).map(luma).max().unwrap() as i32;
    let max_srgb = bgra.chunks(4).map(luma).max().unwrap() as i32;
    eprintln!("brightest pixel luma: Rgba8Unorm {max_ref}, Bgra8UnormSrgb {max_srgb}");
    assert!(
        (max_ref - max_srgb).abs() <= max_ref / 10 + 6,
        "sRGB target brightness {max_srgb} far from Unorm {max_ref}"
    );
}

/// Degenerate scales and sizes must be clamped, never producing a zero-sized
/// or over-limit offscreen texture (a wgpu validation error), and a size change
/// must rebuild the offscreen texture cleanly.
#[test]
fn clamps_degenerate_scale_and_size() {
    let Some(gpu) = gpu() else { return };
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, format);
    let p = params(1, Horizon::Pines);
    let not_flat = |px: &[u8]| px.chunks(4).any(|c| c != &px[0..4]);

    let scope = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
    for scale in [0.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0, 4.0] {
        let px = render_target(&gpu, &mut renderer, &p, format, (W, H), (W, H), scale);
        assert!(not_flat(&px), "scale {scale} rendered a flat fill");
    }
    // Zero size: the target is real, the renderer is told (0,0). Only
    // "no panic, no validation error" is required here.
    render_target(&gpu, &mut renderer, &p, format, (W, H), (0, 0), 1.0);
    // Over the device's max texture dimension.
    render_target(&gpu, &mut renderer, &p, format, (W, H), (u32::MAX, 16), 1.0);
    // Resize to a different target.
    let small = render_target(&gpu, &mut renderer, &p, format, (128, 72), (128, 72), 0.5);
    assert_eq!(small.len(), 128 * 72 * 4);
    assert!(not_flat(&small), "resized render is a flat fill");
    let error = pollster::block_on(scope.pop());
    assert!(error.is_none(), "wgpu validation error: {error:?}");
    eprintln!("degenerate scale/size cases ran with no validation error");
}

/// The land is drawn at the target's own resolution, so a small render scale
/// must not blur it or make it blocky: the bottom third of the picture (all
/// land) barely differs between a quarter-scale and a full-scale render.
#[test]
fn land_is_drawn_at_full_resolution() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let (w, h) = (640u32, 360u32);
    let from = (h * 2 / 3) as usize * (w * 4) as usize;
    for hz in [Horizon::Pines, Horizon::Forest, Horizon::Mountains, Horizon::Lake] {
        // No stars: they are sky, drawn at the offscreen resolution.
        let p = SceneParams { star_density: 0.0, ..params(6, hz) };
        let mut shot = |scale| {
            render_target(&gpu, &mut renderer, &p, wgpu::TextureFormat::Rgba8Unorm, (w, h), (w, h), scale)
        };
        let (coarse, fine) = (shot(0.25), shot(1.0));
        let total: u64 = coarse[from..]
            .iter()
            .zip(&fine[from..])
            .map(|(a, b)| u64::from(a.abs_diff(*b)))
            .sum();
        let mean = total as f64 / (coarse.len() - from) as f64;
        eprintln!("{hz:?}: mean abs difference {mean:.3} (of 255)");
        assert!(mean < 0.3, "{hz:?}: the land changes with the render scale ({mean:.3})");
    }
}

/// Natural trees change the outlines in the Realistic look and nothing in
/// Efficient, which ignores the setting.
#[test]
fn natural_trees_differ_from_simple_ones_only_in_realistic() {
    use aursavr::scene::{Realism, TreeShape};
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let (w, h) = (640u32, 360u32);
    for hz in [Horizon::Forest, Horizon::Pines] {
        let shot = |realism, tree_shape, renderer: &mut Renderer| {
            let p = SceneParams { realism, tree_shape, star_density: 0.0, ..params(6, hz) };
            render_target(&gpu, renderer, &p, wgpu::TextureFormat::Rgba8Unorm, (w, h), (w, h), 1.0)
        };
        let simple = shot(Realism::Realistic, TreeShape::Simple, &mut renderer);
        let natural = shot(Realism::Realistic, TreeShape::Natural, &mut renderer);
        let changed = simple
            .chunks_exact(4)
            .zip(natural.chunks_exact(4))
            .filter(|(a, b)| a.iter().zip(b.iter()).any(|(x, y)| x.abs_diff(*y) > 8))
            .count();
        eprintln!("{hz:?}: {changed} pixels differ by more than 8 between simple and natural");
        // Pines has few trees at this size (about 350 pixels); forest has about 2300.
        assert!(changed >= 200, "{hz:?}: natural trees look like simple ones ({changed})");

        let eff_simple = shot(Realism::Efficient, TreeShape::Simple, &mut renderer);
        let eff_natural = shot(Realism::Efficient, TreeShape::Natural, &mut renderer);
        assert!(eff_simple == eff_natural, "{hz:?}: Efficient must ignore tree_shape");
    }
}

/// Every horizon style draws with either tree shape, deterministically, and
/// not as a blank frame.
#[test]
fn every_horizon_renders_with_either_tree_shape() {
    use aursavr::scene::{Realism, TreeShape};
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    for hz in Horizon::ALL {
        for tree_shape in TreeShape::ALL {
            let p = SceneParams { realism: Realism::Realistic, tree_shape, ..params(3, hz) };
            let a = render(&gpu, &mut renderer, &p);
            let b = render(&gpu, &mut renderer, &p);
            assert!(a == b, "{hz:?} {tree_shape:?}: not deterministic");
            let lumas: Vec<u32> = a.chunks_exact(4).map(luma).collect();
            let (lo, hi) = (lumas.iter().min().unwrap(), lumas.iter().max().unwrap());
            assert!(hi > lo, "{hz:?} {tree_shape:?}: blank frame");
        }
    }
}

/// Render the land of `hz` (no stars) at `w` x `h` with the given look.
fn lit(
    gpu: &Gpu,
    renderer: &mut Renderer,
    hz: Horizon,
    realism: aursavr::scene::Realism,
    tree_light: aursavr::scene::TreeLight,
    (w, h): (u32, u32),
) -> Vec<u8> {
    let p = SceneParams { realism, tree_light, star_density: 0.0, ..params(6, hz) };
    render_target(gpu, renderer, &p, wgpu::TextureFormat::Rgba8Unorm, (w, h), (w, h), 1.0)
}

fn changed_pixels(a: &[u8], b: &[u8]) -> usize {
    a.chunks_exact(4)
        .zip(b.chunks_exact(4))
        .filter(|(p, q)| p.iter().zip(q.iter()).any(|(x, y)| x.abs_diff(*y) > 2))
        .count()
}

/// The aurora's light on the land stays in the land's band, shows in the
/// Realistic look only, and grows with the level.
#[test]
fn tree_light_changes_only_the_land_band_and_only_in_realistic() {
    use aursavr::scene::{Realism, TreeLight};
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let (w, h) = (640u32, 360u32);
    for hz in [Horizon::Forest, Horizon::Pines] {
        let mut shot = |realism, light| lit(&gpu, &mut renderer, hz, realism, light, (w, h));
        let off = shot(Realism::Realistic, TreeLight::Off);
        let soft = shot(Realism::Realistic, TreeLight::Soft);
        let rich = shot(Realism::Realistic, TreeLight::Rich);

        // The sky (the top 60% of the rows) is not touched.
        let sky = (h * 6 / 10) as usize * (w * 4) as usize;
        assert!(off[..sky] == rich[..sky], "{hz:?}: light leaks into the sky");

        let (n_soft, n_rich) = (changed_pixels(&off, &soft), changed_pixels(&off, &rich));
        eprintln!("{hz:?}: {n_soft} pixels lit by soft, {n_rich} by rich");
        assert!(n_soft >= 300, "{hz:?}: soft light changes almost nothing ({n_soft})");
        assert!(n_rich > n_soft, "{hz:?}: rich is no wider than soft ({n_rich} <= {n_soft})");

        let eff_off = shot(Realism::Efficient, TreeLight::Off);
        let eff_rich = shot(Realism::Efficient, TreeLight::Rich);
        assert!(eff_off == eff_rich, "{hz:?}: Efficient must ignore tree_light");
    }
}

/// The rim's and the mist's sizes are fractions of the picture, so twice the
/// picture has about four times the lit pixels.
#[test]
fn tree_light_scales_with_the_picture() {
    use aursavr::scene::{Realism, TreeLight};
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let count = |size, renderer: &mut Renderer| {
        let off = lit(&gpu, renderer, Horizon::Forest, Realism::Realistic, TreeLight::Off, size);
        let on = lit(&gpu, renderer, Horizon::Forest, Realism::Realistic, TreeLight::Rich, size);
        changed_pixels(&off, &on) as f64
    };
    let ratio = count((1280, 720), &mut renderer) / count((640, 360), &mut renderer);
    eprintln!("lit pixels, 720p over 360p: {ratio:.2}");
    assert!((3.0..=5.0).contains(&ratio), "the lit area does not scale with the picture ({ratio:.2})");
}

/// The land's rows of a picture (below the top 60%, which is above every
/// landscape).
fn land_rows(px: &[u8], (w, h): (u32, u32)) -> &[u8] {
    &px[(h * 6 / 10) as usize * (w * 4) as usize..]
}

/// The nearest ground holds still: it does not follow the pan, so it cannot
/// shimmer as it creeps. Only `near_from` places it. (The camera's drift is
/// not tested here: it also moves the aurora in the land's rows, which hides
/// what the land did.)
#[test]
fn near_layer_ignores_the_pan() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (640u32, 360u32);
    for hz in [Horizon::Forest, Horizon::Pines] {
        let base = SceneParams { star_density: 0.0, ..params(6, hz) };
        let mut shot = |p: SceneParams| {
            render_target(&gpu, &mut renderer, &p, wgpu::TextureFormat::Rgba8Unorm, size, size, 1.0)
        };
        let still = shot(base);
        let panned = shot(SceneParams { pan: 0.4, ..base });
        let moved = shot(SceneParams { near_from: 4.0, ..base });
        let n = |a: &Vec<u8>, b: &Vec<u8>| changed_pixels(land_rows(a, size), land_rows(b, size));
        let (n_pan, n_near) = (n(&still, &panned), n(&still, &moved));
        eprintln!("{hz:?}: pan {n_pan}, near_from {n_near} land pixels changed");
        assert!(n_near > 0, "{hz:?}: near_from leaves the land alone");
        assert!(n_pan * 2 < n_near, "{hz:?}: the near layer follows the pan ({n_pan} vs {n_near})");
    }
}

/// `near_from` places the land and nothing else, deterministically.
#[test]
fn near_from_moves_only_the_land() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (640u32, 360u32);
    let sky = (size.1 * 6 / 10) as usize * (size.0 * 4) as usize;
    for hz in Horizon::ALL {
        let base = SceneParams { star_density: 0.0, ..params(4, hz) };
        let mut shot = |near_from| {
            let p = SceneParams { near_from, ..base };
            render_target(&gpu, &mut renderer, &p, wgpu::TextureFormat::Rgba8Unorm, size, size, 1.0)
        };
        let (a, b) = (shot(0.0), shot(4.0));
        assert!(a[..sky] == b[..sky], "{hz:?}: near_from changed the sky");
        assert!(a[sky..] != b[sky..], "{hz:?}: near_from left the land alone");
        assert!(b == shot(4.0), "{hz:?}: not deterministic");
    }
}

/// Render `hz` in `realism` with the near land on `from`, fading to `to`.
fn fading(
    gpu: &Gpu,
    renderer: &mut Renderer,
    hz: Horizon,
    realism: aursavr::scene::Realism,
    (near_from, near_to, near_fade): (f32, f32, f32),
    size: (u32, u32),
) -> Vec<u8> {
    let p = SceneParams { realism, near_from, near_to, near_fade, star_density: 0.0, ..params(6, hz) };
    render_target(gpu, renderer, &p, wgpu::TextureFormat::Rgba8Unorm, size, size, 1.0)
}

/// While the fade is 0 the second stretch is not drawn at all.
#[test]
fn fade_zero_ignores_the_second_stretch() {
    use aursavr::scene::Realism;
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    for realism in [Realism::Efficient, Realism::Realistic] {
        for hz in Horizon::ALL {
            let mut shot = |to| fading(&gpu, &mut renderer, hz, realism, (0.0, to, 0.0), (640, 360));
            assert!(shot(0.0) == shot(5.0), "{realism:?} {hz:?}: a held land drew the next stretch");
        }
    }
}

/// A finished fade is the next stretch, held.
#[test]
fn a_full_fade_is_the_next_stretch() {
    use aursavr::scene::Realism;
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    for realism in [Realism::Efficient, Realism::Realistic] {
        for hz in Horizon::ALL {
            let mut shot = |near| fading(&gpu, &mut renderer, hz, realism, near, (640, 360));
            let (done, held) = (shot((0.0, 5.0, 1.0)), shot((5.0, 5.0, 0.0)));
            let n = changed_pixels(&done, &held);
            assert_eq!(n, 0, "{realism:?} {hz:?}: a full fade differs from the held stretch");
        }
    }
}

/// Half way through a fade every pixel is a mix of the two ends (so the near
/// trees fade rather than slide or grow), and only the land changes.
#[test]
fn a_half_fade_lies_between_the_ends() {
    use aursavr::scene::Realism;
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (640u32, 360u32);
    let sky = (size.1 * 6 / 10) as usize * (size.0 * 4) as usize;
    for realism in [Realism::Efficient, Realism::Realistic] {
        for hz in Horizon::ALL {
            let mut shot = |near| fading(&gpu, &mut renderer, hz, realism, near, size);
            let (start, mid, end) = (shot((0.0, 5.0, 0.0)), shot((0.0, 5.0, 0.5)), shot((0.0, 5.0, 1.0)));
            assert!(start[..sky] == mid[..sky] && mid[..sky] == end[..sky], "{realism:?} {hz:?}: sky");
            for (i, m) in mid.iter().enumerate() {
                let (lo, hi) = (i32::from(start[i].min(end[i])), i32::from(start[i].max(end[i])));
                let m = i32::from(*m);
                assert!(
                    m + 2 >= lo && m <= hi + 2,
                    "{realism:?} {hz:?}: byte {i} is {m}, outside {lo}..{hi}"
                );
            }
            let (a, b) = (changed_pixels(&start, &mid), changed_pixels(&mid, &end));
            eprintln!("{realism:?} {hz:?}: half fade differs from the ends in {a} and {b} pixels");
            assert!(a >= 100 && b >= 100, "{realism:?} {hz:?}: the half fade is not a mix ({a}, {b})");
        }
    }
}

/// A fade renders on every horizon in both looks, deterministically, and not
/// as a blank frame (the lake keeps its reflection in the same texture).
#[test]
fn a_fade_renders_on_every_horizon_deterministically() {
    use aursavr::scene::Realism;
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    for realism in [Realism::Efficient, Realism::Realistic] {
        for hz in Horizon::ALL {
            let mut shot = || fading(&gpu, &mut renderer, hz, realism, (0.0, 5.0, 0.5), (256, 144));
            let a = shot();
            assert!(a == shot(), "{realism:?} {hz:?}: not deterministic");
            let lumas: Vec<u32> = a.chunks_exact(4).map(luma).collect();
            let (lo, hi) = (lumas.iter().min().unwrap(), lumas.iter().max().unwrap());
            assert!(hi > lo, "{realism:?} {hz:?}: blank frame");
        }
    }
}

/// The picture must not step when a fade starts or ends. The rim of aurora
/// light under the near trees is wider than the 4-pixel outline ramp only on a
/// big enough picture, so this is tested at 1280x720 (the small pictures of
/// the other fade tests never exercise it).
#[test]
fn a_fade_starts_and_ends_without_a_step_in_the_rim_light() {
    use aursavr::scene::Realism;
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (1280u32, 720u32);
    for hz in [Horizon::Pines, Horizon::Forest, Horizon::Lake] {
        let mut shot = |near| fading(&gpu, &mut renderer, hz, Realism::Realistic, near, size);
        let held = shot((0.0, 5.0, 0.0));
        let barely = shot((0.0, 5.0, 0.001));
        let next = shot((5.0, 5.0, 0.0));
        let nearly = shot((0.0, 5.0, 0.999));
        let (start, end) = (changed_pixels(&held, &barely), changed_pixels(&next, &nearly));
        eprintln!("{hz:?}: {start} pixels step as a fade starts, {end} as it ends");
        assert_eq!(start, 0, "{hz:?}: the picture steps as a fade starts");
        assert_eq!(end, 0, "{hz:?}: the picture steps as a fade ends");
    }
}

// ---- occasions ---------------------------------------------------------

/// A Realistic scene with no stars, at `size` pixels, full resolution.
fn scene(gpu: &Gpu, renderer: &mut Renderer, p: &SceneParams, size: (u32, u32)) -> Vec<u8> {
    render_target(gpu, renderer, p, wgpu::TextureFormat::Rgba8Unorm, size, size, 1.0)
}

fn realistic(hz: Horizon) -> SceneParams {
    let realism = aursavr::scene::Realism::Realistic;
    SceneParams { realism, star_density: 0.0, ..params(6, hz) }
}

fn a_meteor() -> aursavr::meteor::Meteor {
    aursavr::meteor::Meteor {
        start: [0.0, 0.8],
        dir: [0.8, -0.6],
        travel: 0.25,
        tail: 0.15,
        glow: 1.0,
    }
}

#[test]
fn a_meteor_brightens_only_the_sky() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (640u32, 360u32);
    let base = realistic(Horizon::Forest);
    let without = scene(&gpu, &mut renderer, &base, size);
    let with = scene(&gpu, &mut renderer, &SceneParams { meteor: Some(a_meteor()), ..base }, size);
    let lit = changed_pixels(&without, &with);
    assert!(lit > 60, "the meteor hardly shows ({lit} pixels)");
    assert!(
        without.chunks_exact(4).zip(with.chunks_exact(4)).all(|(a, b)| luma(b) + 3 >= luma(a)),
        "a meteor darkened something"
    );
    assert!(land_rows(&without, size) == land_rows(&with, size), "the meteor reaches the land");
}

#[test]
fn a_meteor_is_a_fine_line_at_the_screens_own_resolution() {
    let Some(gpu) = gpu() else { return };
    for format in [wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureFormat::Rgba8UnormSrgb] {
        let mut renderer = Renderer::new(&gpu.device, &gpu.queue, format);
        let size = (1280u32, 720u32);
        let base = realistic(Horizon::Forest);
        // Flying level along a boundary between two pixel rows, head at x = 0.
        let level = aursavr::meteor::Meteor { start: [-0.15, 0.8], dir: [1.0, 0.0], ..a_meteor() };
        // The sky drawn small, as on a big screen.
        let mut shot = |p: &SceneParams| {
            render_target(&gpu, &mut renderer, p, format, size, size, 0.32)
        };
        let without = shot(&base);
        let with = shot(&SceneParams { meteor: Some(level), ..base });
        // Just behind the head, where it is brightest.
        let x = size.0 / 2 - 16;
        let gain: Vec<u32> = (0..size.1)
            .map(|y| {
                let i = ((y * size.0 + x) * 4) as usize;
                luma(&with[i..i + 4]).saturating_sub(luma(&without[i..i + 4]))
            })
            .collect();
        let peak = gain.iter().copied().max().unwrap_or(0);
        assert!(peak > 100, "{format:?}: the meteor hardly shows ({peak})");
        let rows = gain.iter().filter(|&&g| g > peak / 2).count();
        assert!(rows <= 2, "{format:?}: the meteor is {rows} rows thick");
    }
}

#[test]
fn a_meteors_glow_is_whole_on_a_tiny_screen() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    // The size of the preview pane in Windows' screensaver dialog.
    let size = (152u32, 112u32);
    let base = realistic(Horizon::Forest);
    let level = aursavr::meteor::Meteor { start: [-0.15, 0.75], dir: [1.0, 0.0], ..a_meteor() };
    let without = scene(&gpu, &mut renderer, &base, size);
    let with = scene(&gpu, &mut renderer, &SceneParams { meteor: Some(level), ..base }, size);
    // Its soft edge reaches two rows either side of the line, at row 28.
    let x = size.0 / 2 - 3;
    let rows = (0..size.1)
        .filter(|y| {
            let i = ((y * size.0 + x) * 4) as usize;
            luma(&with[i..i + 4]) > luma(&without[i..i + 4]) + 20
        })
        .count();
    assert!(rows >= 4, "the glow is cut to {rows} rows");
}

#[test]
fn the_land_hides_a_meteor() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (640u32, 360u32);
    // Flying level, low down in the near forest and in the lake.
    let low = aursavr::meteor::Meteor { start: [-0.15, 0.05], dir: [1.0, 0.0], ..a_meteor() };
    for hz in [Horizon::Forest, Horizon::Lake] {
        let base = realistic(hz);
        let without = scene(&gpu, &mut renderer, &base, size);
        let with = scene(&gpu, &mut renderer, &SceneParams { meteor: Some(low), ..base }, size);
        assert!(without == with, "{hz:?}: the meteor shows through the land");
    }
}

#[test]
fn stars_are_small() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (640u32, 360u32);
    let base = realistic(Horizon::Forest);
    let without = scene(&gpu, &mut renderer, &base, size);
    let with = scene(&gpu, &mut renderer, &SceneParams { star_density: 0.5, ..base }, size);
    // Pixels each star clearly brightens, and how many stars there are: each
    // lit pixel with no lit pixel to its left or above starts one.
    let lit: Vec<bool> = without
        .chunks_exact(4)
        .zip(with.chunks_exact(4))
        .map(|(a, b)| luma(b) > luma(a) + 20)
        .collect();
    let w = size.0 as usize;
    let pixels = lit.iter().filter(|l| **l).count();
    let stars = (0..lit.len())
        .filter(|&i| lit[i] && !(i % w > 0 && lit[i - 1]) && !(i >= w && lit[i - w]))
        .count();
    assert!(stars > 50, "only {stars} stars");
    let each = pixels as f32 / stars as f32;
    assert!(each < 1.9, "each star covers {each} pixels");
}

#[test]
fn efficient_ignores_the_meteor() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let base = params(6, Horizon::Pines);
    let flown = SceneParams { meteor: Some(a_meteor()), ..base };
    assert!(render(&gpu, &mut renderer, &base) == render(&gpu, &mut renderer, &flown));
}

/// The window's warm pixels as (x, y): far redder than anything else drawn
/// with the lights off.
fn warm(px: &[u8], (w, _): (u32, u32)) -> Vec<(u32, u32)> {
    px.chunks_exact(4)
        .enumerate()
        .filter(|(_, c)| c[0] > 120 && u16::from(c[0]) > u16::from(c[2]) + 60)
        .map(|(i, _)| (i as u32 % w, i as u32 / w))
        .collect()
}

#[test]
fn the_cabin_shows_on_every_horizon_and_leaves_the_sky() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    // Landscape and portrait: the yard must stay on a narrow screen.
    for size in [(640u32, 360u32), (360, 640)] {
        for hz in Horizon::ALL {
            let base = realistic(hz);
            let plain = scene(&gpu, &mut renderer, &base, size);
            let home = scene(&gpu, &mut renderer, &SceneParams { window: 1.0, ..base }, size);
            let sky = (size.1 * 6 / 10) as usize * (size.0 * 4) as usize;
            assert!(plain[..sky] == home[..sky], "{hz:?} {size:?}: the cabin reaches the sky");
            let changed = changed_pixels(&plain, &home);
            assert!(changed >= 100, "{hz:?} {size:?}: no cabin ({changed} pixels)");
            let window = warm(&home, size);
            assert!(window.len() >= 4, "{hz:?} {size:?}: no lit window ({})", window.len());
            assert!(
                window.iter().all(|&(x, _)| x > size.0 / 20 && x < size.0 - size.0 / 20),
                "{hz:?} {size:?}: the window is at the screen's edge"
            );
            assert!(warm(&plain, size).is_empty(), "{hz:?}: the window test is not specific");
        }
    }
}

#[test]
fn a_dim_window_is_dimmer() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (640u32, 360u32);
    let mut red = |window| {
        let p = SceneParams { window, ..realistic(Horizon::Pines) };
        let px = scene(&gpu, &mut renderer, &p, size);
        px.chunks_exact(4).map(|c| u64::from(c[0])).sum::<u64>()
    };
    let (none, dim, full) = (red(0.0), red(0.5), red(1.0));
    assert!(dim < full, "dim {dim} is not below full {full}");
    assert!(none != dim);
}

#[test]
fn efficient_ignores_the_window_and_lights() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    for hz in Horizon::ALL {
        let base = params(6, hz);
        let dressed = SceneParams { window: 1.0, lights: 1.0, ..base };
        assert!(
            render(&gpu, &mut renderer, &base) == render(&gpu, &mut renderer, &dressed),
            "{hz:?}"
        );
    }
}

#[test]
fn the_cabin_moves_with_the_stretch() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (640u32, 360u32);
    let mut middle = |near_from| {
        let p = SceneParams { near_from, window: 1.0, ..realistic(Horizon::Forest) };
        let at = warm(&scene(&gpu, &mut renderer, &p, size), size);
        assert!(!at.is_empty(), "no window at {near_from}");
        at.iter().map(|&(x, _)| f64::from(x)).sum::<f64>() / at.len() as f64
    };
    let (a, b) = (middle(0.0), middle(4.0));
    assert!((a - b).abs() > 10.0, "the cabin stayed put ({a} and {b})");
}

#[test]
fn a_fade_with_the_cabin_has_no_step() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (640u32, 360u32);
    for hz in [Horizon::Forest, Horizon::Flat, Horizon::Lake] {
        let base = SceneParams { window: 1.0, lights: 1.0, ..realistic(hz) };
        let mut shot = |near_from, near_to, near_fade| {
            let p = SceneParams { near_from, near_to, near_fade, ..base };
            scene(&gpu, &mut renderer, &p, size)
        };
        let (hold_a, hold_b) = (shot(0.0, 0.0, 0.0), shot(4.0, 4.0, 0.0));
        let start = changed_pixels(&hold_a, &shot(0.0, 4.0, 1e-6));
        let end = changed_pixels(&hold_b, &shot(0.0, 4.0, 1.0));
        assert_eq!((start, end), (0, 0), "{hz:?}: a step at a fade's end");
    }
}

/// The pixels, as indices, inside a box (columns `x0..x1`, rows from the
/// top `y0..y1`) that differ between two pictures.
fn changed_in_box(a: &[u8], b: &[u8], width: u32, (x0, x1, y0, y1): (u32, u32, u32, u32)) -> Vec<usize> {
    let mut found = Vec::new();
    for y in y0..y1 {
        for x in x0..x1 {
            let i = (y * width + x) as usize * 4;
            if a[i..i + 3].iter().zip(&b[i..i + 3]).any(|(p, q)| p.abs_diff(*q) > 2) {
                found.push(i / 4);
            }
        }
    }
    found
}

/// Where the first cabin's smoke goes: a box above its yard's trees, from
/// the window's pixels (the chimney stands to the window's right).
fn smoke_box(lit: &[u8], size: (u32, u32)) -> (u32, u32, u32, u32) {
    let window = warm(lit, size);
    assert!(!window.is_empty(), "no window to find the cabin by");
    let n = window.len() as f64;
    let wx = window.iter().map(|&(x, _)| f64::from(x)).sum::<f64>() / n;
    let wy = window.iter().map(|&(_, y)| f64::from(y)).sum::<f64>() / n;
    let h = f64::from(size.1);
    let foot = wy + 0.012 * h;
    // Above the tallest tree (0.085 up) and below where the smoke fades out
    // (0.24 up from the bottom), drifting either way.
    let top = (foot - 0.17 * h).max(0.76 * h);
    let bottom = foot - 0.09 * h;
    assert!(bottom - top > 0.015 * h, "no room for smoke ({top}..{bottom})");
    ((wx - 0.08 * h).max(0.0) as u32, (wx + 0.1 * h).min(f64::from(size.0)) as u32, top as u32, bottom as u32)
}

#[test]
fn the_chimney_smokes_on_every_horizon_and_the_smoke_drifts() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (1280u32, 720u32);
    for hz in Horizon::ALL {
        let mut at = |window, time| {
            let p = SceneParams { window, time, ..realistic(hz) };
            scene(&gpu, &mut renderer, &p, size)
        };
        let (bare, lit) = (at(0.0, 12.5), at(1.0, 12.5));
        let area = smoke_box(&lit, size);
        let smoke = changed_in_box(&bare, &lit, size.0, area);
        assert!(smoke.len() >= 40, "{hz:?}: no smoke above the trees ({} pixels in {area:?})", smoke.len());
        // Later it is a different plume.
        let (bare_later, lit_later) = (at(0.0, 19.0), at(1.0, 19.0));
        let later = changed_in_box(&bare_later, &lit_later, size.0, area);
        let moved = smoke.iter().filter(|i| !later.contains(i)).count() + later.iter().filter(|i| !smoke.contains(i)).count();
        assert!(moved >= 20, "{hz:?}: the smoke stood still ({moved} pixels differ)");
    }
}

// ---- festivals: the lights' colours and the window's picture -------------

use aursavr::festivals::{Look, Motif, Palette};

const PALETTES: [Palette; 11] = [
    Palette::Pink,
    Palette::Green,
    Palette::Tricolour,
    Palette::RedWhite,
    Palette::Pastel,
    Palette::Orange,
    Palette::Gold,
    Palette::Red,
    Palette::Blue,
    Palette::Rainbow,
    Palette::Purple,
];

const MOTIFS: [Motif; 15] = [
    Motif::Heart,
    Motif::Shamrock,
    Motif::Egg,
    Motif::Menorah,
    Motif::Kinara,
    Motif::Candles,
    Motif::Crescent,
    Motif::Poppy,
    Motif::Pi,
    Motif::Lantern,
    Motif::Diya,
    Motif::Flower,
    Motif::Maple,
    Motif::Globe,
    Motif::Star,
];

fn festive(hz: Horizon, palette: Palette, motif: Motif, count: u8) -> SceneParams {
    SceneParams {
        window: 1.0,
        lights: 1.0,
        festival: Look { palette, motif, count, ..Look::NONE },
        ..realistic(hz)
    }
}

/// Saturated red pixels: a red bulb, not the sky or a window.
fn reds(px: &[u8]) -> usize {
    px.chunks_exact(4).filter(|c| c[0] > 200 && c[1] < 110 && c[2] < 110).count()
}

#[test]
fn every_palette_recolours_the_lights_and_classic_keeps_its_reds() {
    let Some(gpu) = gpu() else { return };
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (1920u32, 1080u32);
    let mut shot = |p: SceneParams| scene(&gpu, &mut renderer, &p, size);
    let classic = shot(festive(Horizon::Pines, Palette::Classic, Motif::None, 0));
    assert!(reds(&classic) >= 6, "classic has {} red pixels", reds(&classic));
    for palette in PALETTES {
        let lit = shot(festive(Horizon::Pines, palette, Motif::None, 0));
        let changed = changed_pixels(&classic, &lit);
        assert!(changed >= 40, "{palette:?}: only {changed} pixels differ from the classic lights");
    }
    // Green and blue palettes have no red bulb at all.
    for palette in [Palette::Green, Palette::Blue] {
        let lit = shot(festive(Horizon::Pines, palette, Motif::None, 0));
        assert!(reds(&lit) * 4 < reds(&classic), "{palette:?}: {} red pixels", reds(&lit));
    }
}

/// A box around the cabin's window, found from the plain picture's warm pixels.
fn window_box(plain: &[u8], size: (u32, u32)) -> (u32, u32, u32, u32) {
    let w = warm(plain, size);
    assert!(!w.is_empty(), "no window");
    let n = w.len() as f64;
    let wx = w.iter().map(|&(x, _)| f64::from(x)).sum::<f64>() / n;
    let wy = w.iter().map(|&(_, y)| f64::from(y)).sum::<f64>() / n;
    let hw = 0.0075 * f64::from(size.1);
    ((wx - hw) as u32, (wx + hw) as u32, (wy - hw) as u32, (wy + hw) as u32)
}

#[test]
fn every_motif_draws_in_the_window() {
    let Some(gpu) = gpu() else { return };
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (1920u32, 1080u32);
    let mut shot = |p: SceneParams| scene(&gpu, &mut renderer, &p, size);
    let plain = shot(festive(Horizon::Pines, Palette::Classic, Motif::None, 0));
    let area = window_box(&plain, size);
    for motif in MOTIFS {
        let pic = shot(festive(Horizon::Pines, Palette::Classic, motif, 4));
        let changed = changed_in_box(&plain, &pic, size.0, area).len();
        assert!(changed >= 10, "{motif:?}: only {changed} window pixels differ");
    }
}

#[test]
fn the_menorah_gains_a_flame_each_night() {
    let Some(gpu) = gpu() else { return };
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (1920u32, 1080u32);
    let mut shot = |p: SceneParams| scene(&gpu, &mut renderer, &p, size);
    let plain = shot(festive(Horizon::Pines, Palette::Classic, Motif::None, 0));
    let area = window_box(&plain, size);
    let mut bright = |count| {
        let pic = shot(festive(Horizon::Pines, Palette::Classic, Motif::Menorah, count));
        let (x0, x1, y0, y1) = area;
        (y0..y1)
            .flat_map(|y| (x0..x1).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let i = (y * size.0 + x) as usize * 4;
                pic[i] > 235 && pic[i + 1] > 200
            })
            .count()
    };
    let (one, four, eight) = (bright(1), bright(4), bright(8));
    assert!(one < four && four < eight, "flames: {one}, {four}, {eight}");
}

// ---- festivals: things drifting through the sky ---------------------------

use aursavr::festivals::{Drift, DriftShape};
use aursavr::scene::Realism;

const SHAPES: [(DriftShape, bool); 8] = [
    (DriftShape::Heart, true),
    (DriftShape::Shamrock, false),
    (DriftShape::Petal, false),
    (DriftShape::Leaf, false),
    (DriftShape::Maple, false),
    (DriftShape::Lantern, true),
    (DriftShape::Confetti, false),
    (DriftShape::Ember, true),
];

fn drifting(hz: Horizon, shape: DriftShape, rising: bool, amount: f32, time: f32) -> SceneParams {
    SceneParams {
        loop_clock: 0.37,
        time,
        festival: Look {
            drift: Some(Drift { shape, amount, colour: Some([1.0, 0.6, 0.4]), rising }),
            ..Look::NONE
        },
        ..realistic(hz)
    }
}

#[test]
fn every_drifting_shape_shows_and_more_of_them_show_more() {
    let Some(gpu) = gpu() else { return };
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (1920u32, 1080u32);
    let mut shot = |p: SceneParams| scene(&gpu, &mut renderer, &p, size);
    let none = shot(SceneParams { loop_clock: 0.37, ..realistic(Horizon::Pines) });
    for (shape, rising) in SHAPES {
        let few = changed_pixels(&none, &shot(drifting(Horizon::Pines, shape, rising, 0.3, 12.5)));
        let many = changed_pixels(&none, &shot(drifting(Horizon::Pines, shape, rising, 1.0, 12.5)));
        assert!(many >= 40, "{shape:?}: only {many} pixels at full amount");
        assert!(few < many, "{shape:?}: {few} at 0.3 against {many} at full");
    }
}

#[test]
fn drifting_shapes_move_over_time_and_efficient_draws_none() {
    let Some(gpu) = gpu() else { return };
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (1280u32, 720u32);
    let mut shot = |p: SceneParams| scene(&gpu, &mut renderer, &p, size);
    let now = drifting(Horizon::Pines, DriftShape::Lantern, true, 1.0, 12.5);
    let (a, b) = (shot(now), shot(SceneParams { loop_clock: 0.372, ..now }));
    assert!(changed_pixels(&a, &b) >= 40, "the lanterns stood still");
    let efficient = SceneParams { realism: Realism::Efficient, ..now };
    let plain = SceneParams { realism: Realism::Efficient, loop_clock: 0.37, ..realistic(Horizon::Pines) };
    assert!(shot(efficient) == shot(plain), "Efficient drew drifting shapes");
}

// ---- a flying saucer -------------------------------------------------------

#[test]
fn a_flying_saucer_shows_only_while_it_is_there_and_not_in_efficient() {
    let Some(gpu) = gpu() else { return };
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (1920u32, 1080u32);
    let mut shot = |p: SceneParams| scene(&gpu, &mut renderer, &p, size);
    let base = SceneParams { loop_clock: 0.37, ..realistic(Horizon::Pines) };
    let none = shot(base);
    let at = |glow: f32| SceneParams {
        ufo: Some(aursavr::surprise::Ufo { place: [0.1, 0.65], glow }),
        ..base
    };
    let seen = changed_pixels(&none, &shot(at(1.0)));
    let half = changed_pixels(&none, &shot(at(0.4)));
    assert!(seen >= 300, "a saucer of only {seen} pixels");
    assert!(half > 0 && changed_pixels(&none, &shot(at(0.0))) == 0, "it did not fade");
    let efficient = SceneParams { realism: Realism::Efficient, ..at(1.0) };
    let plain = SceneParams { realism: Realism::Efficient, ..base };
    assert!(shot(efficient) == shot(plain), "Efficient drew a saucer");
}

// ---- the moon's looks ----------------------------------------------------

fn moon_at(hz: Horizon, look: aursavr::moon::MoonLook) -> SceneParams {
    let mut p = SceneParams { loop_clock: 0.37, moon_look: look, ..realistic(hz) };
    aursavr::scene::add_moon(&mut p, true, Some(0.5));
    p.moon_look = look;
    p
}

#[test]
fn an_eclipse_reddens_the_moon_and_a_ring_adds_light_round_it() {
    let Some(gpu) = gpu() else { return };
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (1920u32, 1080u32);
    let mut shot = |p: SceneParams| scene(&gpu, &mut renderer, &p, size);
    let plain = shot(moon_at(Horizon::Pines, aursavr::moon::MoonLook::PLAIN));
    let red = shot(moon_at(Horizon::Pines, aursavr::moon::MoonLook { tint: [0.52, 0.14, 0.07], ..aursavr::moon::MoonLook::PLAIN }));
    let big = shot(moon_at(Horizon::Pines, aursavr::moon::MoonLook { scale: 1.3, ..aursavr::moon::MoonLook::PLAIN }));
    let ring = shot(moon_at(Horizon::Pines, aursavr::moon::MoonLook { ring: 1.0, ..aursavr::moon::MoonLook::PLAIN }));
    let (r, g, b, n) = bright_sums(&red);
    let (pr, pg, pb, pn) = bright_sums(&plain);
    assert!(n > 100 && pn > 100, "no moon: {n} {pn}");
    // Red against plain: the blue and green fall much more than the red.
    assert!(b * pr < pb * r * 6 / 10 && g * pr < pg * r * 8 / 10, "not red: {r},{g},{b} against {pr},{pg},{pb}");
    assert!(changed_pixels(&plain, &big) > 100, "the big moon is the same size");
    assert!(changed_pixels(&plain, &ring) > 200, "no ring");
}

/// The summed red, green and blue of the brightest pixels (over 150 in any
/// channel) in a picture, and how many there are.
fn bright_sums(img: &[u8]) -> (u64, u64, u64, u64) {
    img.chunks(4).filter(|c| c[0].max(c[1]).max(c[2]) > 150).fold((0, 0, 0, 0), |a, c| {
        (a.0 + u64::from(c[0]), a.1 + u64::from(c[1]), a.2 + u64::from(c[2]), a.3 + 1)
    })
}

// ---- the Star of Bethlehem ---------------------------------------------

#[test]
fn the_star_of_bethlehem_lights_the_sky_only_and_grows_with_its_strength() {
    let Some(gpu) = gpu() else { return };
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (1280u32, 720u32);
    for hz in Horizon::ALL {
        let base = realistic(hz);
        let mut shot = |bethlehem| scene(&gpu, &mut renderer, &SceneParams { bethlehem, ..base }, size);
        let (none, dim, full) = (shot(0.0), shot(0.4), shot(1.0));
        let (lit_dim, lit_full) = (changed_pixels(&none, &dim), changed_pixels(&none, &full));
        assert!(lit_full >= 300, "{hz:?}: the star hardly shows ({lit_full} pixels)");
        assert!(lit_dim > 0 && lit_dim < lit_full, "{hz:?}: dim {lit_dim}, full {lit_full}");
        assert!(
            none.chunks_exact(4).zip(full.chunks_exact(4)).all(|(a, b)| luma(b) + 3 >= luma(a)),
            "{hz:?}: the star darkened something"
        );
        // It is warm: its brightest changed pixel is gold, not blue.
        let brightest = none
            .chunks_exact(4)
            .zip(full.chunks_exact(4))
            .filter(|(a, b)| a != b)
            .map(|(_, b)| b)
            .max_by_key(|b| luma(b))
            .unwrap();
        assert!(brightest[0] >= brightest[2], "{hz:?}: not warm ({brightest:?})");
        // Tall and thin, with a ray: it spans more rows than a round glow would.
        let rows: std::collections::BTreeSet<u32> = none
            .chunks_exact(4)
            .zip(full.chunks_exact(4))
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .map(|(i, _)| i as u32 / size.0)
            .collect();
        assert!(rows.len() >= 60, "{hz:?}: only {} rows", rows.len());
    }
}

/// Each launch hangs the star in a place of its own (a bright point must not
/// sit on the same pixels start after start): it lands where `star_place`
/// says, and the places differ.
#[test]
fn the_star_of_bethlehem_hangs_in_a_different_place_for_each_launch() {
    let Some(gpu) = gpu() else { return };
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (1280u32, 720u32);
    let mut found = Vec::new();
    for seed in 1..=8u32 {
        let base = SceneParams { seed, ..realistic(Horizon::Pines) };
        let none = scene(&gpu, &mut renderer, &base, size);
        let full = scene(&gpu, &mut renderer, &SceneParams { bethlehem: 1.0, ..base }, size);
        // Where the light it added is, by weight.
        let (mut sum, mut cx, mut cy) = (0.0f64, 0.0f64, 0.0f64);
        for (i, (a, b)) in none.chunks_exact(4).zip(full.chunks_exact(4)).enumerate() {
            let w = f64::from(luma(b).saturating_sub(luma(a)));
            sum += w;
            cx += w * f64::from(i as u32 % size.0);
            cy += w * f64::from(i as u32 / size.0);
        }
        assert!(sum > 3000.0, "seed {seed}: the star hardly shows");
        let (cx, cy) = (cx / sum, cy / sum);
        let at = aursavr::planets::star_place(seed);
        let (want_x, want_y) = ((0.5 + f64::from(at[0])) * f64::from(size.0), (1.0 - f64::from(at[1])) * f64::from(size.1));
        assert!((cx - want_x).abs() < 25.0, "seed {seed}: star at x {cx:.0}, place says {want_x:.0}");
        // (Its tail trails below the middle, so the weight sits a little low.)
        assert!((cy - want_y).abs() < 60.0, "seed {seed}: star at y {cy:.0}, place says {want_y:.0}");
        found.push((cx, cy));
    }
    let spread = |f: fn(&(f64, f64)) -> f64| {
        let v: Vec<f64> = found.iter().map(f).collect();
        v.iter().cloned().fold(f64::MIN, f64::max) - v.iter().cloned().fold(f64::MAX, f64::min)
    };
    assert!(spread(|p| p.0) > 250.0, "the star hardly moves from side to side: {found:?}");
    assert!(spread(|p| p.1) > 40.0, "the star hardly moves up and down: {found:?}");
}

#[test]
fn efficient_draws_no_star_of_bethlehem() {
    let Some(gpu) = gpu() else { return };
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let base = params(6, Horizon::Pines);
    let lit = SceneParams { bethlehem: 1.0, ..base };
    assert!(render(&gpu, &mut renderer, &base) == render(&gpu, &mut renderer, &lit));
}

#[test]
fn icicles_hang_from_the_roof_edge_only_when_snow_lies() {
    let Some(gpu) = gpu() else { return };
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (1920u32, 1080u32);
    for hz in [Horizon::Pines, Horizon::Forest, Horizon::Lake, Horizon::Flat] {
        let mut shot = |snow| {
            let p = SceneParams { window: 1.0, snow, ..realistic(hz) };
            scene(&gpu, &mut renderer, &p, size)
        };
        let (bare, snowy) = (shot(0.0), shot(0.9));
        // A box under the first cabin's right-hand slope (no window there).
        let (wx, wy, h) = {
            let w = warm(&snowy, size);
            assert!(!w.is_empty(), "{hz:?}: no window");
            let n = w.len() as f64;
            (
                w.iter().map(|&(x, _)| f64::from(x)).sum::<f64>() / n,
                w.iter().map(|&(_, y)| f64::from(y)).sum::<f64>() / n,
                f64::from(size.1),
            )
        };
        let foot = wy + 0.012 * h;
        let cx = wx + 0.011 * h;      // the cabin's middle
        // Just under the right slope: 0.008..0.026 along, 0.006..0.020 up.
        let area = (
            (cx + 0.004 * h) as u32,
            (cx + 0.030 * h) as u32,
            (foot - 0.026 * h) as u32,
            (foot - 0.006 * h) as u32,
        );
        let pale_in = |px: &[u8]| {
            (area.2..area.3)
                .flat_map(|y| (area.0..area.1).map(move |x| (x, y)))
                .filter(|&(x, y)| {
                    let i = (y * size.0 + x) as usize * 4;
                    px[i + 2] > 120 && px[i + 1] > 105
                })
                .count()
        };
        let (a, b) = (pale_in(&bare), pale_in(&snowy));
        assert!(b >= a + 10, "{hz:?}: no icicles under the roof ({a} pale pixels bare, {b} with snow)");
    }
}

/// Pixels that are pale and bright all over: a snowman's body, not snow in
/// the dark or a warm window.
fn pale(px: &[u8]) -> usize {
    px.chunks_exact(4).filter(|c| c[0] > 135 && c[1] > 145 && c[2] > 165).count()
}

#[test]
fn the_village_has_a_snowman_when_there_is_snow_and_not_before() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (1280u32, 720u32);
    for hz in [Horizon::Pines, Horizon::Forest, Horizon::Lake, Horizon::Flat] {
        let mut shot = |village, snow| {
            let p = SceneParams { window: 1.0, village, snow, ..realistic(hz) };
            scene(&gpu, &mut renderer, &p, size)
        };
        let (without, with) = (pale(&shot(0.0, 0.9)), pale(&shot(1.0, 0.9)));
        assert!(with >= without + 20, "{hz:?}: no snowman in the snow ({without} pale pixels, {with} with the village)");
        let (bare_without, bare_with) = (pale(&shot(0.0, 0.0)), pale(&shot(1.0, 0.0)));
        assert!(bare_with < bare_without + 10, "{hz:?}: a snowman with no snow ({bare_without} and {bare_with})");
    }
}

/// The village's second cabin, lit, beside the first, on every horizon.
#[test]
fn the_village_adds_a_lit_lodge_beside_the_cabin() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    for size in [(1280u32, 720u32), (640, 360), (360, 640)] {
        for hz in Horizon::ALL {
            let base = SceneParams { window: 1.0, ..realistic(hz) };
            let one = scene(&gpu, &mut renderer, &base, size);
            let two = scene(&gpu, &mut renderer, &SceneParams { village: 1.0, ..base }, size);
            let sky = (size.1 * 6 / 10) as usize * (size.0 * 4) as usize;
            assert!(one[..sky] == two[..sky], "{hz:?} {size:?}: the village reaches the sky");
            let changed = changed_pixels(&one, &two);
            assert!(changed >= 150, "{hz:?} {size:?}: no second cabin ({changed} pixels)");
            let (first, both) = (warm(&one, size), warm(&two, size));
            assert!(both.len() >= first.len() + 6, "{hz:?} {size:?}: no second lit window");
            // A window well away from the first cabin's, and on the screen.
            let mid = first.iter().map(|&(x, _)| f64::from(x)).sum::<f64>() / first.len() as f64;
            let apart = f64::from(size.1) * 0.1;
            assert!(
                both.iter().any(|&(x, _)| (f64::from(x) - mid).abs() > apart),
                "{hz:?} {size:?}: the second window is beside the first"
            );
            assert!(
                both.iter().all(|&(x, _)| x > size.0 / 40 && x < size.0 - size.0 / 40),
                "{hz:?} {size:?}: a window is at the screen's edge"
            );
        }
    }
}

#[test]
fn the_village_needs_the_cabin_and_the_realistic_look() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (640u32, 360u32);
    for hz in Horizon::ALL {
        let bare = realistic(hz);
        let alone = scene(&gpu, &mut renderer, &SceneParams { village: 1.0, ..bare }, size);
        assert!(alone == scene(&gpu, &mut renderer, &bare, size), "{hz:?}: a lodge with no cabin");
        let efficient = params(6, hz);
        let dressed = SceneParams { window: 1.0, village: 1.0, lights: 1.0, ..efficient };
        assert!(
            render(&gpu, &mut renderer, &efficient) == render(&gpu, &mut renderer, &dressed),
            "{hz:?}: Efficient shows the village"
        );
    }
}

#[test]
fn a_dim_village_is_dimmer() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (640u32, 360u32);
    let mut red = |village| {
        let p = SceneParams { window: 1.0, village, ..realistic(Horizon::Pines) };
        let px = scene(&gpu, &mut renderer, &p, size);
        px.chunks_exact(4).map(|c| u64::from(c[0])).sum::<u64>()
    };
    let (dim, full) = (red(0.2), red(1.0));
    assert!(dim < full, "dim {dim} is not below full {full}");
}

#[test]
fn a_fade_with_the_village_has_no_step() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (640u32, 360u32);
    for hz in Horizon::ALL {
        let base = SceneParams { window: 1.0, village: 1.0, lights: 1.0, ..realistic(hz) };
        let mut shot = |near_from, near_to, near_fade| {
            let p = SceneParams { near_from, near_to, near_fade, ..base };
            scene(&gpu, &mut renderer, &p, size)
        };
        let (hold_a, hold_b) = (shot(0.0, 0.0, 0.0), shot(4.0, 4.0, 0.0));
        let start = changed_pixels(&hold_a, &shot(0.0, 4.0, 1e-6));
        let end = changed_pixels(&hold_b, &shot(0.0, 4.0, 1.0));
        assert_eq!((start, end), (0, 0), "{hz:?}: a step at a fade's end");
    }
}

#[test]
fn more_of_the_calendar_lights_more_bulbs() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (1280u32, 720u32);
    for hz in [Horizon::Pines, Horizon::Flat] {
        let base = SceneParams { window: 1.0, ..realistic(hz) };
        let dark = scene(&gpu, &mut renderer, &base, size);
        let mut lit = |lights| {
            let px = scene(&gpu, &mut renderer, &SceneParams { lights, ..base }, size);
            changed_pixels(&dark, &px)
        };
        let (first, half, all) = (lit(0.1), lit(0.5), lit(1.0));
        eprintln!("{hz:?}: {first}, {half}, {all} pixels lit");
        assert!(first > 0, "{hz:?}: the first night lights nothing");
        assert!(first < half && half < all, "{hz:?}: {first}, {half}, {all}");
        assert!(all >= 200, "{hz:?}: all the lights hardly show ({all} pixels)");
    }
}

#[test]
fn no_lights_without_the_cabin() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let base = realistic(Horizon::Pines);
    let lit = SceneParams { lights: 1.0, ..base };
    assert!(render(&gpu, &mut renderer, &base) == render(&gpu, &mut renderer, &lit));
}

/// `/warm` builds everything the saver builds, with no window.
#[test]
fn warm_up_builds_the_renderer_without_a_window() {
    if let Err(e) = aursavr::warm::run() {
        panic!("{e}");
    }
}

fn a_burst(center: [f32; 2], radius: f32, age: f32) -> aursavr::fireworks::Burst {
    aursavr::fireworks::Burst { center, radius, age, color: [1.0, 0.62, 0.18], seed: 0.3 }
}

fn burst_in(p: SceneParams, b: aursavr::fireworks::Burst) -> SceneParams {
    SceneParams { bursts: [None, Some(b), None], ..p }
}

/// The pixels that are brighter in `b` than in `a` by more than `by`.
fn brighter(a: &[u8], b: &[u8], by: u32) -> Vec<usize> {
    a.chunks_exact(4)
        .zip(b.chunks_exact(4))
        .enumerate()
        .filter(|(_, (a, b))| luma(b) > luma(a) + by)
        .map(|(i, _)| i)
        .collect()
}

#[test]
fn a_burst_lights_only_the_sky_around_it() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (640u32, 360u32);
    let base = realistic(Horizon::Forest);
    let without = scene(&gpu, &mut renderer, &base, size);
    let burst = burst_in(base, a_burst([0.1, 0.65], 0.11, 0.4));
    let with = scene(&gpu, &mut renderer, &burst, size);
    let lit = brighter(&without, &with, 40);
    assert!(lit.len() > 200, "the burst hardly shows ({} pixels)", lit.len());
    assert!(
        without.chunks_exact(4).zip(with.chunks_exact(4)).all(|(a, b)| luma(b) + 3 >= luma(a)),
        "a burst darkened something"
    );
    assert!(land_rows(&without, size) == land_rows(&with, size), "the burst reaches the land");
    // Nothing further from where it burst than its sparks fly and fall.
    let (cx, cy) = (0.6 * size.0 as f32, (1.0 - 0.65) * size.1 as f32);
    let reach = (0.11 + 0.04) * size.1 as f32;
    for i in brighter(&without, &with, 3) {
        let (x, y) = ((i as u32 % size.0) as f32, (i as u32 / size.0) as f32);
        assert!((x - cx).abs() <= reach && (y - cy).abs() <= reach, "lit at {x},{y}");
    }
}

#[test]
fn the_land_hides_a_burst() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (640u32, 360u32);
    for hz in [Horizon::Forest, Horizon::Lake] {
        let base = realistic(hz);
        let without = scene(&gpu, &mut renderer, &base, size);
        let low = burst_in(base, a_burst([0.0, 0.045], 0.03, 0.4));
        assert!(scene(&gpu, &mut renderer, &low, size) == without, "{hz:?}: shows through");
    }
}

#[test]
fn a_burst_fades_out() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (640u32, 360u32);
    let base = realistic(Horizon::Forest);
    let without = scene(&gpu, &mut renderer, &base, size);
    let mut glow = |age| {
        let p = burst_in(base, a_burst([0.0, 0.65], 0.11, age));
        let with = scene(&gpu, &mut renderer, &p, size);
        brighter(&without, &with, 40).len()
    };
    let (young, old) = (glow(0.3), glow(0.95));
    assert!(young > 200 && young > 8 * old, "{young} pixels young, {old} old");
}

#[test]
fn a_bursts_sparks_are_fine_at_the_screens_own_resolution() {
    let Some(gpu) = gpu() else { return };
    let size = (1280u32, 720u32);
    let base = realistic(Horizon::Forest);
    let burst = burst_in(base, a_burst([0.0, 0.65], 0.11, 0.4));
    for format in [wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureFormat::Rgba8UnormSrgb] {
        let mut renderer = Renderer::new(&gpu.device, &gpu.queue, format);
        let mut lit = |scale| {
            let mut shot =
                |p: &SceneParams| render_target(&gpu, &mut renderer, p, format, size, size, scale);
            brighter(&shot(&base), &shot(&burst), 60).len()
        };
        let (small_sky, full_sky) = (lit(0.32), lit(1.0));
        assert!(full_sky > 300, "{format:?}: hardly shows ({full_sky})");
        // The same sparks however small the sky is drawn.
        assert!(small_sky.abs_diff(full_sky) * 10 < full_sky, "{format:?}: {small_sky} {full_sky}");
        // Fine streaks with sky between them, not a filled disc.
        let disc = std::f32::consts::PI * (0.11 * size.1 as f32).powi(2);
        assert!((small_sky as f32) < 0.2 * disc, "{format:?}: {small_sky} of a disc of {disc}");
    }
}

#[test]
fn a_burst_shows_on_a_tiny_screen_and_not_in_efficient() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (152u32, 112u32);
    let base = realistic(Horizon::Forest);
    let burst = burst_in(base, a_burst([0.0, 0.65], 0.11, 0.4));
    let without = scene(&gpu, &mut renderer, &base, size);
    let with = scene(&gpu, &mut renderer, &burst, size);
    assert!(brighter(&without, &with, 40).len() > 15, "the burst is lost");
    let plain = params(6, Horizon::Pines);
    let flown = burst_in(plain, a_burst([0.0, 0.65], 0.11, 0.4));
    assert!(render(&gpu, &mut renderer, &plain) == render(&gpu, &mut renderer, &flown));
}

/// The mean brightness of the bottom `rows` rows.
fn foot_luma(px: &[u8], (w, h): (u32, u32), rows: u32) -> f32 {
    let from = ((h - rows) * w * 4) as usize;
    let sum: u32 = px[from..].chunks_exact(4).map(luma).sum();
    sum as f32 / (rows * w) as f32
}

#[test]
fn settled_snow_whitens_the_ground_and_leaves_the_trees_dark() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (640u32, 360u32);
    for hz in [Horizon::Pines, Horizon::Mountains, Horizon::Forest, Horizon::Lake] {
        let base = realistic(hz);
        let without = scene(&gpu, &mut renderer, &base, size);
        let with = scene(&gpu, &mut renderer, &SceneParams { snow: 1.0, ..base }, size);
        // The sky above the tallest land is as it was.
        let sky = (size.0 * (size.1 * 6 / 10) * 4) as usize;
        assert!(without[..sky] == with[..sky], "{hz:?}: the sky changed");
        let (was, is) = (foot_luma(&without, size, 2), foot_luma(&with, size, 2));
        assert!(is > was + 40.0, "{hz:?}: the ground went from {was} to {is}");
        // A dusting is in between.
        let half = scene(&gpu, &mut renderer, &SceneParams { snow: 0.25, ..base }, size);
        let some = foot_luma(&half, size, 2);
        assert!(some > was + 5.0 && some < is - 5.0, "{hz:?}: {was} {some} {is}");
    }
    // Tree bodies stay as dark as ever: among the pixels of a forest that the
    // near trees cover, many keep their colour under full snow.
    let base = realistic(Horizon::Forest);
    let without = scene(&gpu, &mut renderer, &base, size);
    let with = scene(&gpu, &mut renderer, &SceneParams { snow: 1.0, ..base }, size);
    let darkest = without.chunks_exact(4).map(luma).min().unwrap();
    let still_dark = without
        .chunks_exact(4)
        .zip(with.chunks_exact(4))
        .filter(|(a, b)| luma(a) <= darkest + 6 && luma(b) <= darkest + 9)
        .count();
    assert!(still_dark > 1500, "only {still_dark} dark pixels left of the trees");
}

#[test]
fn a_snowy_foreground_fade_starts_and_ends_on_a_hold() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (640u32, 360u32);
    for hz in [Horizon::Pines, Horizon::Lake] {
        let base = SceneParams { snow: 1.0, ..realistic(hz) };
        let mut shot = |near_from, near_to, near_fade| {
            let p = SceneParams { near_from, near_to, near_fade, ..base };
            scene(&gpu, &mut renderer, &p, size)
        };
        assert!(shot(0.0, 0.0, 0.0) == shot(0.0, 3.5, 0.0), "{hz:?}: start");
        assert!(shot(3.5, 0.0, 0.0) == shot(0.0, 3.5, 1.0), "{hz:?}: end");
    }
}

/// The pixels falling flakes brighten, at `clock` in their loop.
fn flakes(
    gpu: &Gpu,
    renderer: &mut Renderer,
    format: wgpu::TextureFormat,
    size: (u32, u32),
    scale: f32,
    clock: f32,
) -> Vec<usize> {
    let base = realistic(Horizon::Forest);
    let snowing = SceneParams { snowfall: 1.0, loop_clock: clock, ..base };
    let without = render_target(gpu, renderer, &base, format, size, size, scale);
    let with = render_target(gpu, renderer, &snowing, format, size, size, scale);
    brighter(&without, &with, 40)
}

#[test]
fn falling_snow_is_fine_sparse_flakes_that_move_down() {
    let Some(gpu) = gpu() else { return };
    let size = (1280u32, 720u32);
    let area = (size.0 * size.1) as usize;
    for format in [wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureFormat::Rgba8UnormSrgb] {
        let mut renderer = Renderer::new(&gpu.device, &gpu.queue, format);
        let now = flakes(&gpu, &mut renderer, format, size, 0.32, 0.1);
        assert!(now.len() > 150, "{format:?}: hardly any snow ({})", now.len());
        assert!(now.len() < area / 200, "{format:?}: a blizzard ({})", now.len());
        // A third of a second later they are a few pixels further down.
        let next = flakes(&gpu, &mut renderer, format, size, 0.32, 0.1 + 1.0 / 1800.0);
        let was: std::collections::HashSet<usize> = now.iter().copied().collect();
        let w = size.0 as isize;
        let matches = |down: isize| {
            next.iter()
                .filter(|&&i| {
                    let from = i as isize - down * w;
                    from >= 0 && was.contains(&(from as usize))
                })
                .count()
        };
        let fell: usize = (3..12).map(matches).sum();
        let rose: usize = (3..12).map(|d| matches(-d)).sum();
        assert!(fell > 2 * rose, "{format:?}: fell {fell}, rose {rose}");
        // The loop closes without a jump.
        assert!(flakes(&gpu, &mut renderer, format, size, 0.32, 0.0)
            == flakes(&gpu, &mut renderer, format, size, 0.32, 1.0));
    }
}

#[test]
fn snow_shows_on_a_tiny_screen_and_not_in_efficient() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let tiny = flakes(&gpu, &mut renderer, format, (152, 112), 1.0, 0.1);
    assert!(tiny.len() > 8, "the snow is lost ({})", tiny.len());
    let plain = params(6, Horizon::Pines);
    let snowy = SceneParams { snow: 1.0, snowfall: 1.0, loop_clock: 0.3, ..plain };
    assert!(render(&gpu, &mut renderer, &plain) == render(&gpu, &mut renderer, &snowy));
}

#[test]
fn the_middle_mountain_is_snowed_wholly() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (640u32, 360u32);
    let base = realistic(Horizon::Mountains);
    let without = scene(&gpu, &mut renderer, &base, size);
    let with = scene(&gpu, &mut renderer, &SceneParams { snow: 1.0, ..base }, size);
    // The typical gain over the part of the picture the middle mountain fills.
    let mut gains: Vec<i32> = (size.1 * 80 / 100..size.1 * 90 / 100)
        .flat_map(|y| (size.0 / 4..size.0 / 2).map(move |x| ((y * size.0 + x) * 4) as usize))
        .map(|i| luma(&with[i..i + 4]) as i32 - luma(&without[i..i + 4]) as i32)
        .collect();
    gains.sort_unstable();
    let gain = gains[gains.len() / 2];
    assert!(gain >= 35, "the middle mountain gained only {gain}");
}

/// The pixels fireflies brighten, with `out` of them out at `clock`.
fn fireflies(
    gpu: &Gpu,
    renderer: &mut Renderer,
    hz: Horizon,
    size: (u32, u32),
    out: f32,
    clock: f32,
) -> Vec<usize> {
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let base = SceneParams { loop_clock: clock, ..realistic(hz) };
    let lit = SceneParams { fireflies: out, ..base };
    let without = render_target(gpu, renderer, &base, format, size, size, 0.5);
    let with = render_target(gpu, renderer, &lit, format, size, size, 0.5);
    let changed = brighter(&without, &with, 25);
    // Nothing else moves: fireflies only add light.
    assert!(without.chunks_exact(4).zip(with.chunks_exact(4)).all(|(a, b)| luma(b) >= luma(a)));
    changed
}

/// A spread of moments across the loop.
const MOMENTS: [f32; 6] = [0.05, 0.21, 0.37, 0.53, 0.69, 0.85];

#[test]
fn fireflies_are_a_few_lights_low_over_the_ground() {
    let Some(gpu) = gpu() else { return };
    let size = (1280u32, 720u32);
    let area = (size.0 * size.1) as usize;
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    for hz in [Horizon::Pines, Horizon::Mountains, Horizon::Forest, Horizon::Lake] {
        let mut all = 0;
        for clock in MOMENTS {
            let lit = fireflies(&gpu, &mut renderer, hz, size, 1.0, clock);
            all += lit.len();
            assert!(lit.len() < area / 1000, "{hz:?}: a swarm ({})", lit.len());
            let highest = lit.iter().map(|i| i / size.0 as usize).min();
            assert!(
                highest.is_none_or(|y| y > size.1 as usize * 82 / 100),
                "{hz:?}: one flies high, at row {highest:?}"
            );
        }
        assert!(all > 150, "{hz:?}: hardly any light ({all})");
    }
    // Fewer at the start of June than at midsummer.
    let count = |renderer: &mut Renderer, out| -> usize {
        MOMENTS
            .iter()
            .map(|&c| fireflies(&gpu, renderer, Horizon::Pines, size, out, c).len())
            .sum()
    };
    let (few, many) = (count(&mut renderer, 0.2), count(&mut renderer, 1.0));
    assert!(few > 0 && few * 2 < many, "{few} then {many}");
}

#[test]
fn fireflies_drift_blink_and_loop() {
    let Some(gpu) = gpu() else { return };
    let size = (1280u32, 720u32);
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let mut at = |clock| fireflies(&gpu, &mut renderer, Horizon::Lake, size, 1.0, clock);
    let now = at(0.3);
    // Four seconds on, other ones are lit, or the same ones elsewhere.
    assert!(now != at(0.3 + 4.0 / 600.0));
    // A thirtieth of a second on, nearly the same light is where it was.
    let next = at(0.3 + 1.0 / 18000.0);
    let kept = now.iter().filter(|i| next.contains(i)).count();
    assert!(kept * 10 > now.len() * 8, "{kept} of {} held", now.len());
    assert!(at(0.0) == at(1.0), "the loop does not close");
}

#[test]
fn fireflies_show_on_a_tiny_screen_and_not_on_snow_or_in_efficient() {
    let Some(gpu) = gpu() else { return };
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, format);
    let tiny: usize = MOMENTS
        .iter()
        .map(|&c| fireflies(&gpu, &mut renderer, Horizon::Pines, (152, 112), 1.0, c).len())
        .sum();
    assert!(tiny > 6, "the fireflies are lost ({tiny})");
    let size = (640, 360);
    for c in MOMENTS {
        let lit = fireflies(&gpu, &mut renderer, Horizon::Flat, size, 1.0, c);
        assert!(lit.is_empty(), "fireflies on the snowfield");
    }
    let plain = params(6, Horizon::Pines);
    let summer = SceneParams { fireflies: 1.0, loop_clock: 0.3, ..plain };
    assert!(render(&gpu, &mut renderer, &plain) == render(&gpu, &mut renderer, &summer));
}

#[test]
fn fireflies_are_warm_in_both_target_formats() {
    let Some(gpu) = gpu() else { return };
    let size = (1280u32, 720u32);
    for format in [wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureFormat::Rgba8UnormSrgb] {
        let mut renderer = Renderer::new(&gpu.device, &gpu.queue, format);
        let (mut red, mut green, mut blue) = (0u32, 0u32, 0u32);
        for clock in MOMENTS {
            let base = SceneParams { loop_clock: clock, ..realistic(Horizon::Pines) };
            let lit = SceneParams { fireflies: 1.0, ..base };
            let a = render_target(&gpu, &mut renderer, &base, format, size, size, 0.5);
            let b = render_target(&gpu, &mut renderer, &lit, format, size, size, 0.5);
            for i in brighter(&a, &b, 25) {
                let px = i * 4;
                red += u32::from(b[px] - a[px].min(b[px]));
                green += u32::from(b[px + 1] - a[px + 1].min(b[px + 1]));
                blue += u32::from(b[px + 2] - a[px + 2].min(b[px + 2]));
            }
        }
        // Yellow-green: nothing like the aurora's teal.
        assert!(green >= red && red > blue * 3 / 2, "{format:?}: {red} {green} {blue}");
    }
}

#[test]
fn fireflies_hover_over_the_near_ground_and_keep_off_the_lake() {
    let Some(gpu) = gpu() else { return };
    let size = (1280u32, 720u32);
    let (w, h) = (size.0 as usize, size.1 as usize);
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    for hz in [Horizon::Pines, Horizon::Mountains, Horizon::Forest, Horizon::Lake] {
        let mut sides = [0usize; 2];
        for clock in MOMENTS {
            let base = SceneParams { loop_clock: clock, ..realistic(hz) };
            let without = scene(&gpu, &mut renderer, &base, size);
            // The near land and its trees are the darkest things there are.
            let darkest = without.chunks_exact(4).map(luma).min().unwrap();
            for i in fireflies(&gpu, &mut renderer, hz, size, 1.0, clock) {
                let (x, y) = (i % w, i / w);
                sides[usize::from(x >= w / 2)] += 1;
                let below = (y..h.min(y + h * 8 / 100))
                    .any(|y| luma(&without[(y * w + x) * 4..][..4]) <= darkest + 8);
                assert!(below, "{hz:?}: one high over the ground at {x},{y}");
            }
        }
        if hz == Horizon::Lake {
            assert!(sides[0] == 0 || sides[1] == 0, "out over the water: {sides:?}");
        }
    }
}

/// The cabin's scene, `spooky` of the way into Halloween.
fn october(hz: Horizon, spooky: f32) -> SceneParams {
    SceneParams { window: 0.7, halloween: spooky, ..realistic(hz) }
}

/// The pixels that differ by more than a little, split into those in the
/// bottom part of the picture and those above it, as (x, y, before, after).
type Changed = Vec<(usize, usize, [u8; 4], [u8; 4])>;

fn changes(a: &[u8], b: &[u8], (w, h): (u32, u32)) -> (Changed, Changed) {
    let (w, h) = (w as usize, h as usize);
    a.chunks_exact(4)
        .zip(b.chunks_exact(4))
        .enumerate()
        .filter(|(_, (a, b))| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 8))
        .map(|(i, (a, b))| (i % w, i / w, a.try_into().unwrap(), b.try_into().unwrap()))
        .partition(|&(_, y, _, _)| y > h * 3 / 4)
}

fn orange(px: [u8; 4]) -> bool {
    u32::from(px[0]) > 60 && px[0] > px[1] && px[1] > px[2]
}

#[test]
fn pumpkins_glow_round_the_cabin_and_more_of_them_towards_the_31st() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (1280u32, 720u32);
    for hz in Horizon::ALL {
        let mut lit = |spooky| {
            let without = scene(&gpu, &mut renderer, &october(hz, 0.0), size);
            let with = scene(&gpu, &mut renderer, &october(hz, spooky), size);
            changes(&without, &with, size).0
        };
        let all = lit(1.0);
        assert!(all.len() > 200, "{hz:?}: no pumpkins ({})", all.len());
        let glowing = all.iter().filter(|c| orange(c.3)).count();
        assert!(glowing > all.len() / 2, "{hz:?}: {glowing} warm of {}", all.len());
        // All of them in the yard: within 0.1 screen heights of its middle.
        let xs = all.iter().map(|c| c.0);
        let across = xs.clone().max().unwrap() - xs.min().unwrap();
        assert!(across < size.1 as usize * 22 / 100, "{hz:?}: spread over {across} px");
        let first = lit(1.0 / 15.0);
        assert!(
            !first.is_empty() && first.len() * 3 < all.len(),
            "{hz:?}: {} then {}",
            first.len(),
            all.len()
        );
    }
    // No cabin, no pumpkins.
    let bare = SceneParams { window: 0.0, ..october(Horizon::Lake, 1.0) };
    let none = SceneParams { halloween: 0.0, ..bare };
    let a = scene(&gpu, &mut renderer, &none, size);
    let b = scene(&gpu, &mut renderer, &bare, size);
    assert!(changes(&a, &b, size).0.is_empty());
}

#[test]
fn pumpkins_flicker_and_keep_still_through_a_foreground_fade() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (640u32, 360u32);
    for hz in [Horizon::Pines, Horizon::Lake] {
        let base = october(hz, 1.0);
        let mut shot = |near_from, near_to, near_fade, loop_clock| {
            let p = SceneParams { near_from, near_to, near_fade, loop_clock, ..base };
            scene(&gpu, &mut renderer, &p, size)
        };
        assert!(shot(0.0, 0.0, 0.0, 0.1) == shot(0.0, 3.5, 0.0, 0.1), "{hz:?}: start");
        assert!(shot(3.5, 0.0, 0.0, 0.1) == shot(0.0, 3.5, 1.0, 0.1), "{hz:?}: end");
        let lower = |a: &[u8], b: &[u8]| changes(a, b, size).0.len();
        let now = shot(0.0, 0.0, 0.0, 0.1);
        let flickered = lower(&now, &shot(0.0, 0.0, 0.0, 0.1 + 0.25 / 600.0));
        assert!(flickered > 0, "{hz:?}: the light does not flicker");
        assert!(shot(0.0, 0.0, 0.0, 0.0) == shot(0.0, 0.0, 0.0, 1.0), "{hz:?}: loop");
    }
}

#[test]
fn bats_are_a_few_dark_shapes_that_cross_the_sky() {
    let Some(gpu) = gpu() else { return };
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (1280u32, 720u32);
    let area = (size.0 * size.1) as usize;
    let mut seen = |spooky, loop_clock| {
        let off = SceneParams { loop_clock, ..october(Horizon::Pines, 0.0) };
        let on = SceneParams { halloween: spooky, ..off };
        let without = scene(&gpu, &mut renderer, &off, size);
        let with = scene(&gpu, &mut renderer, &on, size);
        changes(&without, &with, size).1
    };
    let mut all = 0;
    let mut early = 0;
    for clock in MOMENTS {
        let bats = seen(1.0, clock);
        all += bats.len();
        early += seen(0.2, clock).len();
        assert!(bats.len() < area / 500, "a swarm ({})", bats.len());
        let darker = |c: &(usize, usize, [u8; 4], [u8; 4])| luma(&c.3) <= luma(&c.2);
        assert!(bats.iter().all(darker), "a bat that shines");
    }
    assert!(all > 300, "no bats to see ({all})");
    assert_eq!(early, 0, "bats before they are due");
    assert!(seen(1.0, 0.3) != seen(1.0, 0.3 + 1.0 / 600.0), "they do not move");
    assert!(seen(1.0, 0.0) == seen(1.0, 1.0), "the loop does not close");
}

#[test]
fn halloween_shows_on_both_formats_and_a_tiny_screen_but_not_in_efficient() {
    let Some(gpu) = gpu() else { return };
    let size = (1280u32, 720u32);
    for format in [wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureFormat::Rgba8UnormSrgb] {
        let mut renderer = Renderer::new(&gpu.device, &gpu.queue, format);
        let mut shot = |spooky| {
            let p = october(Horizon::Pines, spooky);
            render_target(&gpu, &mut renderer, &p, format, size, size, 0.5)
        };
        let (lower, _) = changes(&shot(0.0), &shot(1.0), size);
        let glowing = lower.iter().filter(|c| orange(c.3)).count();
        assert!(glowing > 100, "{format:?}: {glowing}");
    }
    let mut renderer =
        Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let tiny = (152u32, 112u32);
    let a = scene(&gpu, &mut renderer, &october(Horizon::Pines, 0.0), tiny);
    let b = scene(&gpu, &mut renderer, &october(Horizon::Pines, 1.0), tiny);
    let glowing = changes(&a, &b, tiny).0.iter().filter(|c| orange(c.3)).count();
    assert!(glowing > 4, "the pumpkins are lost ({glowing})");
    let plain = params(6, Horizon::Pines);
    let spooky = SceneParams { window: 0.7, halloween: 1.0, loop_clock: 0.3, ..plain };
    assert!(render(&gpu, &mut renderer, &plain) == render(&gpu, &mut renderer, &spooky));
}

// ---- the moon ----------------------------------------------------------

fn a_moon(phase: f32) -> aursavr::moon::Moon {
    aursavr::moon::Moon { phase, place: [0.0, 0.75], radius: 0.022 }
}

/// The pixel (x, y) of the moon's centre on a `size` screen with no camera.
fn moon_pixel(m: &aursavr::moon::Moon, size: (u32, u32)) -> (i32, i32) {
    (
        ((0.5 + m.place[0]) * size.0 as f32) as i32,
        ((1.0 - m.place[1]) * size.1 as f32) as i32,
    )
}

/// The summed brightness of the pixels in a box, `x0..x1` by `y0..y1`.
fn box_luma(px: &[u8], width: u32, (x0, x1): (i32, i32), (y0, y1): (i32, i32)) -> u32 {
    let mut sum = 0;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = ((y as u32 * width + x as u32) * 4) as usize;
            sum += luma(&px[i..i + 4]);
        }
    }
    sum
}

#[test]
fn a_full_moon_lights_the_sky_and_leaves_the_land_alone() {
    let Some(gpu) = gpu() else { return };
    for format in [wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureFormat::Rgba8UnormSrgb] {
        let mut renderer = Renderer::new(&gpu.device, &gpu.queue, format);
        let size = (640u32, 360u32);
        let base = realistic(Horizon::Forest);
        let mut shot = |p: &SceneParams| render_target(&gpu, &mut renderer, p, format, size, size, 1.0);
        let without = shot(&base);
        let moon = a_moon(0.5);
        let with = shot(&SceneParams { moon: Some(moon), ..base });
        let lit = changed_pixels(&without, &with);
        assert!(lit > 150, "{format:?}: the moon hardly shows ({lit} pixels)");
        let (cx, cy) = moon_pixel(&moon, size);
        let i = ((cy as u32 * size.0 + cx as u32) * 4) as usize;
        assert!(luma(&with[i..i + 4]) > 450, "{format:?}: the full disc is dim: {:?}", &with[i..i + 4]);
        assert!(land_rows(&without, size) == land_rows(&with, size), "the moon reaches the land");
    }
}

#[test]
fn a_waxing_moon_is_lit_on_its_right_and_a_waning_one_on_its_left() {
    let Some(gpu) = gpu() else { return };
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (1280u32, 720u32);
    let base = realistic(Horizon::Forest);
    for (phase, right_is_brighter) in [(0.25, true), (0.75, false)] {
        let moon = a_moon(phase);
        let p = SceneParams { moon: Some(moon), ..base };
        let px = scene(&gpu, &mut renderer, &p, size);
        let (cx, cy) = moon_pixel(&moon, size);
        let r = (moon.radius * size.1 as f32) as i32;
        let rows = (cy - r / 2, cy + r / 2);
        let left = box_luma(&px, size.0, (cx - r + 2, cx - 2), rows);
        let right = box_luma(&px, size.0, (cx + 2, cx + r - 2), rows);
        let (bright, dim) = if right_is_brighter { (right, left) } else { (left, right) };
        // (The glow lies over the dark side too, so it is not black.)
        assert!(bright > 2 * dim, "phase {phase}: bright side {bright}, dim side {dim}");
    }
}

#[test]
fn the_moon_moves_with_the_sky() {
    let Some(gpu) = gpu() else { return };
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (640u32, 360u32);
    let base = SceneParams { moon: Some(a_moon(0.5)), ..realistic(Horizon::Forest) };
    // The brightest column: where the disc's middle is.
    let column = |px: &[u8]| {
        (0..size.0)
            .max_by_key(|&x| {
                (0..size.1 / 2).map(|y| luma(&px[((y * size.0 + x) * 4) as usize..][..4])).sum::<u32>()
            })
            .unwrap()
    };
    let still = column(&scene(&gpu, &mut renderer, &base, size));
    let drifted = column(&scene(&gpu, &mut renderer, &SceneParams { camera: [0.05, 0.0], ..base }, size));
    // The camera moved right by 0.05 screen heights (18 px): the sky, and
    // the moon in it, go left.
    assert!(still.abs_diff(320) <= 2, "the moon is at column {still}");
    assert!((14..=22).contains(&(still - drifted)), "moved from {still} to {drifted}");
}

#[test]
fn the_land_hides_the_moon_and_efficient_draws_none() {
    let Some(gpu) = gpu() else { return };
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (640u32, 360u32);
    // Sunk into the land and the lake: its halo may light the sky above, but
    // the disc and everything under the ground's top must stay unlit.
    let low = aursavr::moon::Moon { place: [0.0, 0.02], ..a_moon(0.5) };
    for hz in [Horizon::Forest, Horizon::Lake] {
        let base = realistic(hz);
        let without = scene(&gpu, &mut renderer, &base, size);
        let with = scene(&gpu, &mut renderer, &SceneParams { moon: Some(low), ..base }, size);
        let bottom = (size.0 * size.1 * 4 * 9 / 100) as usize; // the lowest 9% of rows
        let start = without.len() - bottom;
        assert!(without[start..] == with[start..], "{hz:?}: the moon shows through the land");
    }
    let efficient = SceneParams { realism: aursavr::scene::Realism::Efficient, ..realistic(Horizon::Pines) };
    let without = scene(&gpu, &mut renderer, &efficient, size);
    let with = scene(&gpu, &mut renderer, &SceneParams { moon: Some(a_moon(0.5)), ..efficient }, size);
    assert!(without == with, "the Efficient look drew a moon");
}

// ---- geese -------------------------------------------------------------

fn a_flock(progress: f32, dir: f32) -> aursavr::wildlife::Flock {
    aursavr::wildlife::Flock { y: 0.7, dir, progress, size: 0.013, count: 7, beat: 0.2, owl: false, sleigh: false }
}

/// The mean x of the pixels that differ between two pictures, or `None`.
fn changed_centre(a: &[u8], b: &[u8], width: u32) -> Option<f32> {
    let (mut sum, mut n) = (0.0f64, 0u32);
    for (i, (p, q)) in a.chunks_exact(4).zip(b.chunks_exact(4)).enumerate() {
        if p.iter().zip(q.iter()).any(|(x, y)| x.abs_diff(*y) > 2) {
            sum += f64::from(i as u32 % width);
            n += 1;
        }
    }
    (n > 0).then(|| (sum / f64::from(n)) as f32)
}

#[test]
fn geese_darken_the_sky_only_and_in_both_formats() {
    let Some(gpu) = gpu() else { return };
    for format in [wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureFormat::Rgba8UnormSrgb] {
        let mut renderer = Renderer::new(&gpu.device, &gpu.queue, format);
        let size = (1280u32, 720u32);
        let base = realistic(Horizon::Forest);
        let mut shot = |p: &SceneParams| render_target(&gpu, &mut renderer, p, format, size, size, 1.0);
        let without = shot(&base);
        let with = shot(&SceneParams { flock: Some(a_flock(0.5, 1.0)), ..base });
        let changed = changed_pixels(&without, &with);
        assert!(changed > 100, "{format:?}: the geese hardly show ({changed} pixels)");
        assert!(
            without.chunks_exact(4).zip(with.chunks_exact(4)).all(|(a, b)| luma(b) <= luma(a) + 3),
            "{format:?}: a goose lit something"
        );
        assert!(land_rows(&without, size) == land_rows(&with, size), "the geese reach the land");
    }
}

#[test]
fn a_flock_is_off_the_screen_at_either_end_of_its_crossing() {
    let Some(gpu) = gpu() else { return };
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (640u32, 360u32);
    let base = realistic(Horizon::Forest);
    let without = scene(&gpu, &mut renderer, &base, size);
    for (progress, dir) in [(0.0, 1.0), (1.0, 1.0), (0.0, -1.0), (1.0, -1.0)] {
        let with = scene(&gpu, &mut renderer, &SceneParams { flock: Some(a_flock(progress, dir)), ..base }, size);
        assert!(without == with, "progress {progress}, heading {dir}: geese on the screen");
    }
}

#[test]
fn a_flock_heads_the_way_it_goes_and_efficient_draws_none() {
    let Some(gpu) = gpu() else { return };
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (1280u32, 720u32);
    let base = realistic(Horizon::Forest);
    let without = scene(&gpu, &mut renderer, &base, size);
    for dir in [1.0f32, -1.0] {
        let early = scene(&gpu, &mut renderer, &SceneParams { flock: Some(a_flock(0.4, dir)), ..base }, size);
        let late = scene(&gpu, &mut renderer, &SceneParams { flock: Some(a_flock(0.6, dir)), ..base }, size);
        let (a, b) = (changed_centre(&without, &early, size.0).unwrap(), changed_centre(&without, &late, size.0).unwrap());
        assert!((b - a) * dir > 100.0, "heading {dir}: centre went from {a} to {b}");
    }
    let efficient = SceneParams { realism: aursavr::scene::Realism::Efficient, ..realistic(Horizon::Pines) };
    let still = scene(&gpu, &mut renderer, &efficient, size);
    let with = scene(&gpu, &mut renderer, &SceneParams { flock: Some(a_flock(0.5, 1.0)), ..efficient }, size);
    assert!(still == with, "the Efficient look drew geese");
}

// ---- Father Christmas's sleigh -----------------------------------------

fn a_sleigh(progress: f32, dir: f32) -> aursavr::wildlife::Flock {
    aursavr::wildlife::Flock {
        y: 0.7,
        dir,
        progress,
        size: 0.024,
        count: aursavr::wildlife::SLEIGH_TEAM,
        beat: 0.3,
        owl: false,
        sleigh: true,
    }
}

/// Pixels that changed and are strongly red: a glowing nose, a red coat.
fn red_changes(a: &[u8], b: &[u8]) -> usize {
    a.chunks_exact(4)
        .zip(b.chunks_exact(4))
        .filter(|(p, q)| p != q && q[0] > 150 && i32::from(q[0]) > i32::from(q[1]) + 80 && i32::from(q[0]) > i32::from(q[2]) + 80)
        .count()
}

#[test]
fn the_sleigh_shows_in_the_sky_with_a_red_nose_in_both_formats_and_leaves_the_land() {
    let Some(gpu) = gpu() else { return };
    for format in [wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureFormat::Rgba8UnormSrgb] {
        let mut renderer = Renderer::new(&gpu.device, &gpu.queue, format);
        let size = (1280u32, 720u32);
        let base = realistic(Horizon::Forest);
        let mut shot = |p: &SceneParams| render_target(&gpu, &mut renderer, p, format, size, size, 1.0);
        let without = shot(&base);
        let with = shot(&SceneParams { flock: Some(a_sleigh(0.5, 1.0)), ..base });
        let changed = changed_pixels(&without, &with);
        assert!(changed > 800, "{format:?}: the sleigh hardly shows ({changed} pixels)");
        let red = red_changes(&without, &with);
        assert!(red >= 4, "{format:?}: no red nose or coat ({red} pixels)");
        assert!(land_rows(&without, size) == land_rows(&with, size), "the sleigh reaches the land");
    }
}

#[test]
fn the_sleigh_is_off_the_screen_at_either_end_of_its_crossing() {
    let Some(gpu) = gpu() else { return };
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (640u32, 360u32);
    let base = realistic(Horizon::Forest);
    let without = scene(&gpu, &mut renderer, &base, size);
    for (progress, dir) in [(0.0, 1.0), (1.0, 1.0), (0.0, -1.0), (1.0, -1.0)] {
        let with = scene(&gpu, &mut renderer, &SceneParams { flock: Some(a_sleigh(progress, dir)), ..base }, size);
        assert!(without == with, "progress {progress}, heading {dir}: the sleigh is on the screen");
    }
}

#[test]
fn the_sleigh_heads_the_way_it_goes_and_efficient_draws_none() {
    let Some(gpu) = gpu() else { return };
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (1280u32, 720u32);
    let base = realistic(Horizon::Forest);
    let without = scene(&gpu, &mut renderer, &base, size);
    for dir in [1.0f32, -1.0] {
        let early = scene(&gpu, &mut renderer, &SceneParams { flock: Some(a_sleigh(0.4, dir)), ..base }, size);
        let late = scene(&gpu, &mut renderer, &SceneParams { flock: Some(a_sleigh(0.6, dir)), ..base }, size);
        let (a, b) = (changed_centre(&without, &early, size.0).unwrap(), changed_centre(&without, &late, size.0).unwrap());
        assert!((b - a) * dir > 100.0, "heading {dir}: centre went from {a} to {b}");
        // The reindeer are in front: the red nose is ahead of the middle.
        let nose = |px: &[u8]| -> f32 {
            let reds: Vec<u32> = without
                .chunks_exact(4)
                .zip(px.chunks_exact(4))
                .enumerate()
                .filter(|(_, (p, q))| p != q && q[0] > 150 && i32::from(q[0]) > i32::from(q[1]) + 80)
                .map(|(i, _)| i as u32 % size.0)
                .collect();
            reds.iter().sum::<u32>() as f32 / reds.len().max(1) as f32
        };
        let middle = changed_centre(&without, &late, size.0).unwrap();
        assert!((nose(&late) - middle) * dir > 0.0, "heading {dir}: the red is behind the middle");
    }
    let efficient = SceneParams { realism: aursavr::scene::Realism::Efficient, ..realistic(Horizon::Pines) };
    let still = scene(&gpu, &mut renderer, &efficient, size);
    let with = scene(&gpu, &mut renderer, &SceneParams { flock: Some(a_sleigh(0.5, 1.0)), ..efficient }, size);
    assert!(still == with, "the Efficient look drew a sleigh");
}

// ---- an owl, a fox and a deer ------------------------------------------

fn an_owl(progress: f32) -> aursavr::wildlife::Flock {
    aursavr::wildlife::Flock { y: 0.5, dir: 1.0, progress, size: 0.047, count: 1, beat: 0.3, owl: true, sleigh: false }
}

#[test]
fn an_owl_is_one_dark_bird_in_both_formats_and_efficient_draws_none() {
    let Some(gpu) = gpu() else { return };
    for format in [wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureFormat::Rgba8UnormSrgb] {
        let mut renderer = Renderer::new(&gpu.device, &gpu.queue, format);
        let size = (1280u32, 720u32);
        let base = realistic(Horizon::Forest);
        let mut shot = |p: &SceneParams| render_target(&gpu, &mut renderer, p, format, size, size, 1.0);
        let without = shot(&base);
        let with = shot(&SceneParams { flock: Some(an_owl(0.5)), ..base });
        let changed = changed_pixels(&without, &with);
        assert!(changed > 150, "{format:?}: the owl hardly shows ({changed} pixels)");
        assert!(
            without.chunks_exact(4).zip(with.chunks_exact(4)).all(|(a, b)| luma(b) <= luma(a) + 3),
            "{format:?}: the owl lit something"
        );
        // One bird is smaller than a flock of seven.
        let flock = shot(&SceneParams { flock: Some(a_flock(0.5, 1.0)), ..base });
        assert!(changed < changed_pixels(&without, &flock) * 2, "{format:?}: {changed} owl pixels");
    }
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (640u32, 360u32);
    let efficient = SceneParams { realism: aursavr::scene::Realism::Efficient, ..realistic(Horizon::Pines) };
    let still = scene(&gpu, &mut renderer, &efficient, size);
    let with = scene(&gpu, &mut renderer, &SceneParams { flock: Some(an_owl(0.5)), ..efficient }, size);
    assert!(still == with, "the Efficient look drew an owl");
    let base = realistic(Horizon::Forest);
    let without = scene(&gpu, &mut renderer, &base, size);
    for progress in [0.0, 1.0] {
        let with = scene(&gpu, &mut renderer, &SceneParams { flock: Some(an_owl(progress)), ..base }, size);
        assert!(without == with, "an owl on the screen at {progress}");
    }
}

fn a_visitor(beast: aursavr::wildlife::Beast, x: f32) -> aursavr::wildlife::Visitor {
    use aursavr::wildlife::Beast;
    let size = match beast {
        Beast::Deer => 0.05,
        Beast::Turkey => 0.042,
        Beast::Rabbit => 0.03,
        Beast::Fox => 0.024,
    };
    aursavr::wildlife::Visitor { beast, x, dir: 1.0, size, gait: 0.2 }
}

#[test]
fn a_visitor_stands_on_the_ground_in_both_formats_and_never_lights_anything() {
    use aursavr::wildlife::Beast;
    let Some(gpu) = gpu() else { return };
    for format in [wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureFormat::Rgba8UnormSrgb] {
        let mut renderer = Renderer::new(&gpu.device, &gpu.queue, format);
        let size = (1280u32, 720u32);
        for hz in [Horizon::Pines, Horizon::Forest, Horizon::Lake] {
            let base = realistic(hz);
            let mut shot = |p: &SceneParams| render_target(&gpu, &mut renderer, p, format, size, size, 1.0);
            let without = shot(&base);
            for beast in [Beast::Deer, Beast::Fox, Beast::Rabbit, Beast::Turkey] {
                let with = shot(&SceneParams { visitor: Some(a_visitor(beast, 0.0)), ..base });
                let changed = changed_pixels(&without, &with);
                assert!(changed > 150, "{format:?} {hz:?} {beast:?}: hardly shows ({changed} pixels)");
                assert!(
                    without.chunks_exact(4).zip(with.chunks_exact(4)).all(|(a, b)| luma(b) <= luma(a) + 3),
                    "{format:?} {hz:?} {beast:?}: lit something"
                );
                // It stands on the ground: nothing above the land's top changes.
                assert!(
                    without[..(size.1 * 2 / 10) as usize * (size.0 * 4) as usize]
                        == with[..(size.1 * 2 / 10) as usize * (size.0 * 4) as usize],
                    "{format:?} {hz:?} {beast:?}: reaches the sky"
                );
            }
        }
    }
}

#[test]
fn a_visitor_is_off_the_screen_at_either_end_and_efficient_draws_none() {
    use aursavr::wildlife::Beast;
    let Some(gpu) = gpu() else { return };
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (640u32, 360u32);
    let base = realistic(Horizon::Pines);
    let without = scene(&gpu, &mut renderer, &base, size);
    for x in [-0.62f32, 0.62] {
        for beast in [Beast::Deer, Beast::Fox, Beast::Rabbit, Beast::Turkey] {
            let with = scene(&gpu, &mut renderer, &SceneParams { visitor: Some(a_visitor(beast, x)), ..base }, size);
            assert!(without == with, "{beast:?} at {x}: on the screen");
        }
    }
    let efficient = SceneParams { realism: aursavr::scene::Realism::Efficient, ..realistic(Horizon::Pines) };
    let still = scene(&gpu, &mut renderer, &efficient, size);
    let with = scene(&gpu, &mut renderer, &SceneParams { visitor: Some(a_visitor(Beast::Deer, 0.0)), ..efficient }, size);
    assert!(still == with, "the Efficient look drew a deer");
}

/// While the foreground fades from one stretch of ground to the next the
/// visitor goes with it: it never pops when a fade begins or ends.
#[test]
fn a_visitor_does_not_pop_when_the_foreground_fades() {
    use aursavr::wildlife::Beast;
    let Some(gpu) = gpu() else { return };
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (1280u32, 720u32);
    let base = realistic(Horizon::Pines);
    let walker = Some(a_visitor(Beast::Deer, 0.0));
    // Only the visitor's own pixels: the picture with it less the one without.
    let mut only = |near_from, near_to, near_fade| {
        let ground = SceneParams { near_from, near_to, near_fade, ..base };
        let a = scene(&gpu, &mut renderer, &ground, size);
        let b = scene(&gpu, &mut renderer, &SceneParams { visitor: walker, ..ground }, size);
        a.chunks_exact(4).zip(b.chunks_exact(4)).map(|(p, q)| luma(p).abs_diff(luma(q))).collect::<Vec<_>>()
    };
    let total = |v: &[u32]| v.iter().map(|&x| x as u64).sum::<u64>();
    let held = only(0.0, 5.0, 0.0);
    let begun = only(0.0, 5.0, 0.001);
    let ending = only(0.0, 5.0, 0.999);
    let arrived = only(5.0, 5.0, 0.0);
    let quarter = only(0.0, 5.0, 0.25);
    let middle = only(0.0, 5.0, 0.5);
    assert!(total(&held) > 5_000, "a deer hardly shows: {}", total(&held));
    let near = |a: &[u32], b: &[u32]| a.iter().zip(b).map(|(x, y)| x.abs_diff(*y) as u64).sum::<u64>();
    assert!(near(&held, &begun) * 50 < total(&held), "a pop as the fade begins: {}", near(&held, &begun));
    assert!(near(&ending, &arrived) * 50 < total(&arrived), "a pop as the fade ends: {}", near(&ending, &arrived));
    // It goes out on the old ground and comes in on the new one: dimmer a
    // quarter of the way through, all but gone half-way, never two at once.
    assert!(total(&quarter) < total(&held) * 3 / 4, "not dimmer at a quarter: {}", total(&quarter));
    assert!(total(&quarter) > total(&held) / 4, "gone at a quarter: {}", total(&quarter));
    assert!(total(&middle) * 10 < total(&held), "still there in the middle: {}", total(&middle));
}

// ---- a loon -------------------------------------------------------------

fn a_loon(x: f32, y: f32, sunk: f32, ring: f32) -> aursavr::wildlife::Loon {
    aursavr::wildlife::Loon { x, y, dir: 1.0, size: 0.05, sunk, ring_x: x, ring }
}

#[test]
fn a_loon_floats_on_the_lake_in_both_formats_and_only_darkens_it() {
    let Some(gpu) = gpu() else { return };
    for format in [wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureFormat::Rgba8UnormSrgb] {
        let mut renderer = Renderer::new(&gpu.device, &gpu.queue, format);
        let size = (1280u32, 720u32);
        let base = realistic(Horizon::Lake);
        let mut shot = |p: &SceneParams| render_target(&gpu, &mut renderer, p, format, size, size, 1.0);
        let without = shot(&base);
        let with = shot(&SceneParams { loon: Some(a_loon(0.1, 0.12, 0.0, 2.0)), ..base });
        let changed = changed_pixels(&without, &with);
        assert!(changed > 200, "{format:?}: the loon hardly shows ({changed} pixels)");
        assert!(
            without.chunks_exact(4).zip(with.chunks_exact(4)).all(|(a, b)| luma(b) <= luma(a) + 3),
            "{format:?}: the loon lit something"
        );
        // Not above the water: nothing in the top third of the picture changes.
        let top = (size.1 / 3) as usize * (size.0 * 4) as usize;
        assert!(without[..top] == with[..top], "{format:?}: the loon reaches the sky");
        // Under, it is gone, and the ring it left on the water is light.
        let under = shot(&SceneParams { loon: Some(a_loon(0.1, 0.12, 1.0, 0.3)), ..base });
        assert!(changed_pixels(&without, &under) > 20, "{format:?}: no ring");
        assert!(
            without.chunks_exact(4).zip(under.chunks_exact(4)).all(|(a, b)| luma(b) + 3 >= luma(a)),
            "{format:?}: a ring darkened the water"
        );
        assert!(without.chunks_exact(4).zip(under.chunks_exact(4)).any(|(a, b)| luma(b) > luma(a) + 6));
    }
}

#[test]
fn a_loon_needs_the_lake_the_realistic_look_and_to_be_on_the_screen() {
    let Some(gpu) = gpu() else { return };
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (640u32, 360u32);
    for hz in [Horizon::Pines, Horizon::Mountains, Horizon::Flat, Horizon::Forest] {
        let base = realistic(hz);
        let without = scene(&gpu, &mut renderer, &base, size);
        let with = scene(&gpu, &mut renderer, &SceneParams { loon: Some(a_loon(0.1, 0.12, 0.0, 2.0)), ..base }, size);
        assert!(without == with, "{hz:?} drew a loon");
    }
    let efficient = SceneParams { realism: aursavr::scene::Realism::Efficient, ..realistic(Horizon::Lake) };
    let still = scene(&gpu, &mut renderer, &efficient, size);
    let with = scene(&gpu, &mut renderer, &SceneParams { loon: Some(a_loon(0.1, 0.12, 0.0, 2.0)), ..efficient }, size);
    assert!(still == with, "the Efficient look drew a loon");
    let base = realistic(Horizon::Lake);
    let without = scene(&gpu, &mut renderer, &base, size);
    for x in [-0.7f32, 0.7] {
        let with = scene(&gpu, &mut renderer, &SceneParams { loon: Some(a_loon(x, 0.12, 0.0, 2.0)), ..base }, size);
        assert!(without == with, "a loon on the screen at {x}");
    }
}

/// The bank fading to a new stretch of ground does not make the loon pop: it
/// goes behind it, or comes out from it, as the bank dissolves.
#[test]
fn a_loon_does_not_pop_when_the_foreground_fades() {
    let Some(gpu) = gpu() else { return };
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (1280u32, 720u32);
    let base = realistic(Horizon::Lake);
    let swimmer = Some(a_loon(0.1, 0.05, 0.0, 2.0));
    let mut only = |near_from, near_to, near_fade| {
        let ground = SceneParams { near_from, near_to, near_fade, ..base };
        let a = scene(&gpu, &mut renderer, &ground, size);
        let b = scene(&gpu, &mut renderer, &SceneParams { loon: swimmer, ..ground }, size);
        a.chunks_exact(4).zip(b.chunks_exact(4)).map(|(p, q)| luma(p).abs_diff(luma(q))).collect::<Vec<_>>()
    };
    let total = |v: &[u32]| v.iter().map(|&x| x as u64).sum::<u64>();
    let near = |a: &[u32], b: &[u32]| a.iter().zip(b).map(|(x, y)| x.abs_diff(*y) as u64).sum::<u64>();
    for (from, to) in [(0.0, 5.0), (5.0, 9.0), (0.0, 7.0)] {
        let held = only(from, to, 0.0);
        let begun = only(from, to, 0.001);
        let ending = only(from, to, 0.999);
        let arrived = only(to, to, 0.0);
        let bigger = total(&held).max(total(&arrived));
        assert!(bigger > 2_000, "{from}->{to}: a loon hardly shows: {} and {}", total(&held), total(&arrived));
        assert!(near(&held, &begun) * 50 < bigger, "{from}->{to}: a pop as the fade begins: {}", near(&held, &begun));
        assert!(near(&ending, &arrived) * 50 < bigger, "{from}->{to}: a pop as it ends: {}", near(&ending, &arrived));
    }
}

// ---- planets -------------------------------------------------------------

fn planet(kind: aursavr::planets::Kind, x: f32, y: f32) -> aursavr::planets::Planet {
    let brightness = match kind {
        aursavr::planets::Kind::Venus => 1.5,
        aursavr::planets::Kind::Jupiter => 1.15,
        aursavr::planets::Kind::Mars => 0.85,
        aursavr::planets::Kind::Saturn => 0.7,
    };
    aursavr::planets::Planet { kind, place: [x, y], brightness }
}

fn two(kind: aursavr::planets::Kind, a: (f32, f32), b: (f32, f32)) -> Option<[aursavr::planets::Planet; 2]> {
    Some([planet(kind, a.0, a.1), planet(kind, b.0, b.1)])
}

#[test]
fn planets_add_a_point_of_light_and_leave_the_land_alone_in_both_formats() {
    use aursavr::planets::Kind;
    let Some(gpu) = gpu() else { return };
    for format in [wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureFormat::Rgba8UnormSrgb] {
        let mut renderer = Renderer::new(&gpu.device, &gpu.queue, format);
        let size = (1280u32, 720u32);
        let base = realistic(Horizon::Forest);
        let mut shot = |p: &SceneParams| render_target(&gpu, &mut renderer, p, format, size, size, 1.0);
        let without = shot(&base);
        let with = shot(&SceneParams { planets: two(Kind::Venus, (-0.2, 0.6), (0.25, 0.5)), ..base });
        // (Pixels that visibly change: the encoding stretches the far tail of a
        // point's glow to a level or two, which no one could see.)
        let changed = without
            .chunks_exact(4)
            .zip(with.chunks_exact(4))
            .filter(|(a, b)| a.iter().zip(b.iter()).any(|(x, y)| x.abs_diff(*y) > 8))
            .count();
        assert!((8..=700).contains(&changed), "{format:?}: {changed} pixels changed visibly");
        assert!(
            without.chunks_exact(4).zip(with.chunks_exact(4)).all(|(a, b)| luma(b) + 2 >= luma(a)),
            "{format:?}: a planet darkened something"
        );
        assert!(land_rows(&without, size) == land_rows(&with, size), "{format:?}: a planet reaches the land");
    }
}

#[test]
fn planets_have_their_colours() {
    use aursavr::planets::Kind;
    let Some(gpu) = gpu() else { return };
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (1280u32, 720u32);
    let base = realistic(Horizon::Forest);
    let without = scene(&gpu, &mut renderer, &base, size);
    let added = |px: &[u8]| {
        let mut sum = [0i64; 3];
        for (a, b) in without.chunks_exact(4).zip(px.chunks_exact(4)) {
            for c in 0..3 {
                sum[c] += i64::from(b[c]) - i64::from(a[c]);
            }
        }
        sum
    };
    let mars = added(&scene(&gpu, &mut renderer, &SceneParams { planets: two(Kind::Mars, (-0.2, 0.6), (0.25, 0.5)), ..base }, size));
    let venus = added(&scene(&gpu, &mut renderer, &SceneParams { planets: two(Kind::Venus, (-0.2, 0.6), (0.25, 0.5)), ..base }, size));
    assert!(mars[0] * 10 > mars[2] * 14, "Mars is not red enough: {mars:?}");
    assert!(venus[2] * 10 > venus[0] * 8, "Venus is not white enough: {venus:?}");
    assert!(venus.iter().sum::<i64>() > mars.iter().sum::<i64>(), "Venus is not brighter than Mars");
}

#[test]
fn planets_move_with_the_sky() {
    use aursavr::planets::Kind;
    let Some(gpu) = gpu() else { return };
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (640u32, 360u32);
    let base = SceneParams { planets: two(Kind::Jupiter, (-0.2, 0.6), (0.25, 0.5)), ..realistic(Horizon::Forest) };
    let without = scene(&gpu, &mut renderer, &SceneParams { planets: None, ..base }, size);
    let still = changed_centre(&without, &scene(&gpu, &mut renderer, &base, size), size.0).unwrap();
    let drifted_params = SceneParams { camera: [0.05, 0.0], ..base };
    let without_drifted = scene(&gpu, &mut renderer, &SceneParams { planets: None, ..drifted_params }, size);
    let drifted = changed_centre(&without_drifted, &scene(&gpu, &mut renderer, &drifted_params, size), size.0).unwrap();
    // The camera moved right by 0.05 screen heights (18 px): the sky, and the
    // planets in it, go left.
    assert!((14.0..=22.0).contains(&(still - drifted)), "moved from {still} to {drifted}");
}

#[test]
fn the_land_hides_planets_and_efficient_draws_none() {
    use aursavr::planets::Kind;
    let Some(gpu) = gpu() else { return };
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (640u32, 360u32);
    for hz in [Horizon::Pines, Horizon::Forest, Horizon::Lake] {
        let base = realistic(hz);
        let without = scene(&gpu, &mut renderer, &base, size);
        let low = scene(&gpu, &mut renderer, &SceneParams { planets: two(Kind::Venus, (-0.2, 0.02), (0.25, 0.03)), ..base }, size);
        assert!(without == low, "{hz:?}: a planet shows through the land");
    }
    let efficient = SceneParams { realism: aursavr::scene::Realism::Efficient, ..realistic(Horizon::Pines) };
    let still = scene(&gpu, &mut renderer, &efficient, size);
    let with = scene(&gpu, &mut renderer, &SceneParams { planets: two(Kind::Venus, (-0.2, 0.6), (0.25, 0.5)), ..efficient }, size);
    assert!(still == with, "the Efficient look drew a planet");
}

// ---- satellites and the Milky Way ----------------------------------------

fn a_satellite(x: f32, y: f32, glow: f32) -> Option<aursavr::satellite::Satellite> {
    Some(aursavr::satellite::Satellite { place: [x, y], glow })
}

fn a_milky_way(strength: f32) -> Option<aursavr::milkyway::MilkyWay> {
    Some(aursavr::milkyway::MilkyWay { dir: [1.0, 0.0], offset: 0.0, core: 0.0, strength })
}

fn mean_luma(px: &[u8], size: (u32, u32), rows: std::ops::Range<u32>) -> f32 {
    let mut sum = 0.0;
    let mut n = 0.0;
    for y in rows {
        for x in 0..size.0 {
            let i = ((y * size.0 + x) * 4) as usize;
            sum += luma(&px[i..i + 4]) as f32;
            n += 1.0;
        }
    }
    sum / n
}

#[test]
fn a_satellite_is_a_small_point_of_light_in_both_formats_and_leaves_the_land_alone() {
    let Some(gpu) = gpu() else { return };
    for format in [wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureFormat::Rgba8UnormSrgb] {
        let mut renderer = Renderer::new(&gpu.device, &gpu.queue, format);
        let size = (1280u32, 720u32);
        let base = realistic(Horizon::Forest);
        let mut shot = |p: &SceneParams| render_target(&gpu, &mut renderer, p, format, size, size, 1.0);
        let without = shot(&base);
        let with = shot(&SceneParams { satellite: a_satellite(0.1, 0.6, 1.0), ..base });
        let changed = without
            .chunks_exact(4)
            .zip(with.chunks_exact(4))
            .filter(|(a, b)| a.iter().zip(b.iter()).any(|(x, y)| x.abs_diff(*y) > 8))
            .count();
        assert!((4..=200).contains(&changed), "{format:?}: {changed} pixels changed visibly");
        assert!(
            without.chunks_exact(4).zip(with.chunks_exact(4)).all(|(a, b)| luma(b) + 2 >= luma(a)),
            "{format:?}: a satellite darkened something"
        );
        assert!(land_rows(&without, size) == land_rows(&with, size), "{format:?}: it reaches the land");
        let dark = shot(&SceneParams { satellite: a_satellite(0.1, 0.6, 0.0), ..base });
        assert!(dark == without, "{format:?}: an unlit satellite drew something");
    }
}

#[test]
fn a_satellite_sits_where_the_sky_puts_it_goes_behind_the_land_and_efficient_draws_none() {
    let Some(gpu) = gpu() else { return };
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (640u32, 360u32);
    let base = realistic(Horizon::Forest);
    let without = scene(&gpu, &mut renderer, &base, size);
    let with = scene(&gpu, &mut renderer, &SceneParams { satellite: a_satellite(0.2, 0.6, 1.0), ..base }, size);
    let at = changed_centre(&without, &with, size.0).expect("a point");
    assert!((at - 448.0).abs() < 2.5, "centre {at}, expected about 448");
    for hz in [Horizon::Pines, Horizon::Forest, Horizon::Lake] {
        let base = realistic(hz);
        let none = scene(&gpu, &mut renderer, &base, size);
        let low = scene(&gpu, &mut renderer, &SceneParams { satellite: a_satellite(-0.2, 0.02, 1.0), ..base }, size);
        assert!(none == low, "{hz:?}: a satellite shows through the land");
    }
    let efficient = SceneParams { realism: aursavr::scene::Realism::Efficient, ..realistic(Horizon::Pines) };
    let still = scene(&gpu, &mut renderer, &efficient, size);
    let with = scene(&gpu, &mut renderer, &SceneParams { satellite: a_satellite(0.2, 0.6, 1.0), ..efficient }, size);
    assert!(still == with, "the Efficient look drew a satellite");
}

#[test]
fn the_milky_way_is_a_faint_band_in_both_formats_that_never_darkens_the_sky() {
    let Some(gpu) = gpu() else { return };
    for format in [wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureFormat::Rgba8UnormSrgb] {
        let mut renderer = Renderer::new(&gpu.device, &gpu.queue, format);
        let size = (640u32, 360u32);
        let base = realistic(Horizon::Pines);
        let mut shot = |p: &SceneParams| render_target(&gpu, &mut renderer, p, format, size, size, 1.0);
        let without = shot(&base);
        let with = shot(&SceneParams { milky_way: a_milky_way(1.0), ..base });
        assert!(
            without.chunks_exact(4).zip(with.chunks_exact(4)).all(|(a, b)| luma(b) + 1 >= luma(a)),
            "{format:?}: the Milky Way darkened something"
        );
        // It runs along sky y = 0.62, which is row 137: bright there, far
        // fainter at the top of the screen, and nothing on the ground.
        let lift = |rows: std::ops::Range<u32>| mean_luma(&with, size, rows.clone()) - mean_luma(&without, size, rows);
        let (on_band, off_band) = (lift(130..145), lift(10..25));
        assert!(on_band > 2.0, "{format:?}: only {on_band} brighter on the band");
        assert!(on_band > 3.0 * off_band.max(0.2), "{format:?}: {on_band} on the band, {off_band} off it");
        assert!(on_band < 40.0, "{format:?}: {on_band} is not faint");
        // The ground is untouched on every horizon (the lake's water too).
        let ground = |px: &[u8]| px[(size.1 * 85 / 100 * size.0 * 4) as usize..].to_vec();
        for hz in [Horizon::Pines, Horizon::Forest, Horizon::Lake] {
            let base = realistic(hz);
            let (a, b) = (shot(&base), shot(&SceneParams { milky_way: a_milky_way(1.0), ..base }));
            assert!(ground(&a) == ground(&b), "{format:?}, {hz:?}: it reaches the ground");
        }
        // Its strength scales it, and none at all is no change.
        let faint = shot(&SceneParams { milky_way: a_milky_way(0.2), ..base });
        let faint_lift = mean_luma(&faint, size, 130..145) - mean_luma(&without, size, 130..145);
        assert!(faint_lift > 0.0 && faint_lift < 0.6 * on_band, "{format:?}: {faint_lift} against {on_band}");
        assert!(shot(&SceneParams { milky_way: a_milky_way(0.0), ..base }) == without, "{format:?}: strength 0 drew");
    }
}

#[test]
fn the_efficient_look_draws_no_milky_way() {
    let Some(gpu) = gpu() else { return };
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm);
    let size = (640u32, 360u32);
    let efficient = SceneParams { realism: aursavr::scene::Realism::Efficient, ..realistic(Horizon::Pines) };
    let still = scene(&gpu, &mut renderer, &efficient, size);
    let with = scene(&gpu, &mut renderer, &SceneParams { milky_way: a_milky_way(1.0), ..efficient }, size);
    assert!(still == with, "the Efficient look drew a Milky Way");
}

#[test]
fn the_milky_ways_stars_glide_as_the_sky_drifts_and_do_not_hop() {
    let Some(gpu) = gpu() else { return };
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, format);
    let size = (640u32, 360u32);
    let texel = 1.0 / size.1 as f32;
    // (The sky's own stars off: they move too, and the screen blend scales
    // what the band adds by what is already there.)
    let base = SceneParams { star_density: 0.0, ..realistic(Horizon::Pines) };
    let mut shot = |camera_x: f32, milky: bool| {
        let p = SceneParams {
            camera: [camera_x, 0.0],
            milky_way: if milky { a_milky_way(1.0) } else { None },
            ..base
        };
        render_target(&gpu, &mut renderer, &p, format, size, size, 1.0)
    };
    // What the Milky Way alone adds, at the camera's place and a quarter of
    // a texel on: a star that hopped would change by its whole brightness at
    // two texels, where one that glides changes by a fraction of it.
    let added = |at: f32, shot: &mut dyn FnMut(f32, bool) -> Vec<u8>| -> Vec<i32> {
        let (with, without) = (shot(at, true), shot(at, false));
        with.iter().zip(&without).map(|(a, b)| i32::from(*a) - i32::from(*b)).collect()
    };
    // (Starting a little off the texel grid: from exactly on it, a quarter of
    // a texel never takes any texel across a boundary, and a hop would not show.)
    let (first, second) = (added(0.4 * texel, &mut shot), added(0.65 * texel, &mut shot));
    let biggest = first.iter().zip(&second).map(|(a, b)| (a - b).abs()).max().unwrap();
    // (A star gliding by a quarter of a texel changes by about 14 levels at
    // most, the brightest one; the dimmest hop is about 22, and the brightest
    // twice that.)
    assert!(biggest <= 18, "a star changed by {biggest} levels in a quarter-texel drift");
    // (And there are stars in it to move: some texels are well above the glow.)
    assert!(first.iter().filter(|&&d| d >= 8).count() > 20, "no stars to test");
}
