//! Headless GPU load generator for comparing renderer changes.
//!
//! Renders the aurora into offscreen targets of the given sizes at a fixed
//! frame rate, with no window and no present, so the frame rate is exact and
//! a locked session or sleeping display cannot throttle it. The scale is
//! budgeted per target exactly as the saver does. Sample the
//! process's GPU engine counters while it runs (see docs/MEASURING.md).
//!
//! Usage: cargo run --release --example bench -- [seconds] [fps] [scale] [WxH ...]
//! Defaults: 30 s, 30 fps, scale 0.5, targets 3440x1440 and 1920x1080.
//! `AURSAVR_SCENE=geese|owl|deer|fox|loon` holds that animal in the picture.
//! `AURSAVR_PLANETS=1` adds the planets. Without it only the geese appear, by `AURSAVR_DATE`; the owl, the walkers
//! and the loon are shown only when asked for.

use aursavr::config::Config;
use aursavr::frame::budgeted_scale;
use aursavr::render::Renderer;
use aursavr::calendar::parse_date;
use aursavr::scene::{decorate, scene_params};
use std::time::{Duration, Instant};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let seconds: f64 = args.first().and_then(|a| a.parse().ok()).unwrap_or(30.0);
    let fps: u32 = args.get(1).and_then(|a| a.parse().ok()).unwrap_or(30);
    let scale: f32 = args.get(2).and_then(|a| a.parse().ok()).unwrap_or(0.5);
    let mut sizes: Vec<(u32, u32)> = args
        .iter()
        .skip(3)
        .filter_map(|a| {
            let (w, h) = a.split_once('x')?;
            Some((w.parse().ok()?, h.parse().ok()?))
        })
        .collect();
    if sizes.is_empty() {
        sizes = vec![(3440, 1440), (1920, 1080)];
    }

    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        ..Default::default()
    }))
    .expect("no wgpu adapter");
    let info = adapter.get_info();
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("bench device"),
        required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
        ..Default::default()
    }))
    .expect("request_device failed");

    let format = wgpu::TextureFormat::Bgra8Unorm;
    // AURSAVR_REALISM=1 benches the Realistic renderer; AURSAVR_DANCE picks
    // its motion style (0 Calm, 1 Rolling, 2 Substorm). AURSAVR_T0 is the animation time the
    // run starts at (default 10 s), and AURSAVR_HORIZON a horizon's config
    // name. AURSAVR_TSTEP adds that many seconds of animation per round of
    // frames, so that a short run samples a long stretch of the animation
    // (the Realistic mode's cost varies with what is in the sky).
    let t0: f32 = std::env::var("AURSAVR_T0").ok().and_then(|v| v.parse().ok()).unwrap_or(10.0);
    let tstep: f32 =
        std::env::var("AURSAVR_TSTEP").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
    let mut cfg = Config::default();
    // AURSAVR_REALISM=0 forces the Efficient look, =1 the Realistic one; the
    // default is whatever the config's default is.
    match std::env::var("AURSAVR_REALISM").as_deref() {
        Ok("0") => cfg.realism = aursavr::scene::Realism::Efficient,
        Ok("1") => cfg.realism = aursavr::scene::Realism::Realistic,
        _ => {}
    }
    cfg.dance = match std::env::var("AURSAVR_DANCE").as_deref() {
        Ok("0") => aursavr::scene::Dance::Calm,
        Ok("1") => aursavr::scene::Dance::Rolling,
        Ok("2") => aursavr::scene::Dance::Substorm,
        _ => cfg.dance,
    };
    // AURSAVR_DETAIL=light|standard|rich picks the Realistic detail level.
    cfg.detail = match std::env::var("AURSAVR_DETAIL").as_deref() {
        Ok("light") => aursavr::scene::Detail::Light,
        Ok("rich") => aursavr::scene::Detail::Rich,
        _ => cfg.detail,
    };
    if let Ok(name) = std::env::var("AURSAVR_HORIZON") {
        match aursavr::scene::Horizon::ALL
            .into_iter()
            .find(|h| format!("{h:?}").to_lowercase() == name)
        {
            Some(h) => cfg.horizon = h,
            None => eprintln!("bench: unknown horizon {name:?}, using the default"),
        }
    }
    let mut targets: Vec<(Renderer, wgpu::TextureView, (u32, u32), u32)> = sizes
        .iter()
        .enumerate()
        .map(|(i, &size)| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("bench target"),
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            (Renderer::new(&device, &queue, format), view, size, 1000 + i as u32)
        })
        .collect();
    eprintln!(
        "bench: {} ({:?}), {fps} fps, scale {scale}, targets {sizes:?}, {seconds} s",
        info.name, info.backend
    );

    // AURSAVR_DATE=MM-DD dresses the scene for that day; without it the bench
    // is the same on any day of the year.
    let date = std::env::var("AURSAVR_DATE").ok().and_then(|v| parse_date(&v));
    // AURSAVR_MOON=0..1 hangs the moon at that phase (0.5 is full); without
    // it there is no moon, so the bench is the same on any night.
    let moon = std::env::var("AURSAVR_MOON").ok().and_then(|v| aursavr::calendar::parse_moon(&v));
    let forced = std::env::var("AURSAVR_SCENE").ok();
    // AURSAVR_PLANETS=1 puts the two planets among the stars.
    let planets = std::env::var("AURSAVR_PLANETS").as_deref() == Ok("1");
    // AURSAVR_MILKYWAY=1 lays the Milky Way across the sky and
    // AURSAVR_SATELLITE=1 holds a satellite in it.
    let milky_way = std::env::var("AURSAVR_MILKYWAY").as_deref() == Ok("1");
    let satellite = std::env::var("AURSAVR_SATELLITE").as_deref() == Ok("1");
    let interval = Duration::from_secs(1) / fps.max(1);
    let start = Instant::now();
    let mut next = start;
    let mut frames = 0u64;
    while start.elapsed().as_secs_f64() < seconds {
        let rounds = (frames / targets.len().max(1) as u64) as f32;
        let t = start.elapsed().as_secs_f32() + t0 + rounds * tstep;
        for (renderer, view, size, seed) in &mut targets {
            let mut params = scene_params(&cfg, t, *seed);
            decorate(&mut params, cfg.occasions, date, t);
            aursavr::scene::add_moon(&mut params, cfg.moon, moon);
            aursavr::scene::add_moon_look(&mut params, cfg.moon, date);
            if planets {
                aursavr::scene::add_planets(&mut params, true);
            }
            if milky_way {
                aursavr::scene::add_milky_way(&mut params, true);
            }
            if satellite {
                params.satellite = Some(aursavr::satellite::Satellite { place: [0.15, 0.6], glow: 0.65 });
            }
            aursavr::scene::add_wildlife(&mut params, cfg.wildlife, date, t);
            // As in the dump: only geese (by date) come out on their own.
            if params.flock.is_some_and(|f| f.owl) {
                params.flock = None;
            }
            params.visitor = None;
            params.loon = None;
            // AURSAVR_SCENE=geese|owl|deer|fox holds that animal in the picture.
            if let Some(what) = forced.as_deref() {
                use aursavr::wildlife::{Beast, Flock, Visitor};
                let flock = |count, size, owl| Flock { y: 0.7, dir: 1.0, progress: 0.5, size, count, beat: (t * 0.37).fract(), owl, sleigh: false };
                let walker = |beast, size| Visitor { beast, x: -0.15, dir: 1.0, size, gait: (t * 0.9).fract() };
                match what {
                    "geese" => params.flock = Some(flock(7, 0.013, false)),
                    "owl" => params.flock = Some(flock(1, 0.047, true)),
                    "deer" => params.visitor = Some(walker(Beast::Deer, 0.05)),
                    "fox" => params.visitor = Some(walker(Beast::Fox, 0.024)),
                    "loon" if params.horizon == aursavr::scene::Horizon::Lake => {
                        let (x, y) = (0.1, 0.12);
                        params.loon = Some(aursavr::wildlife::Loon { x, y, dir: 1.0, size: 0.05, sunk: 0.0, ring_x: x, ring: 2.0 });
                    }
                    _ => {}
                }
            }
            let mut encoder = device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("bench") });
            renderer.render(&mut encoder, view, *size, budgeted_scale(scale, *size), &params);
            queue.submit([encoder.finish()]);
            frames += 1;
        }
        device.poll(wgpu::PollType::wait_indefinitely()).expect("poll failed");
        next += interval;
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        } else {
            next = now;
        }
    }
    let elapsed = start.elapsed().as_secs_f64();
    eprintln!(
        "bench: {frames} frames in {elapsed:.1} s ({:.2} ms per frame)",
        1000.0 * elapsed / frames.max(1) as f64
    );
}
