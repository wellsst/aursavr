//! Render a few frames to PNG for eyeballing the shader.
//!
//! Usage: cargo run --example dump -- <output dir> [width height scale]
//!
//! Defaults: 1920x1080 at scale 0.5. The scale is budgeted for the size
//! exactly as the full-screen saver does (`frame::budgeted_scale`).
//!
//! Environment:
//! - `AURSAVR_REALISM=1` renders the Realistic mode.
//! - `AURSAVR_DANCE=0|1|2` picks its motion style (calm, rolling, substorm).
//! - `AURSAVR_INTENSITY=<0.2..2.0>` sets the intensity (default 1.0).
//! - `AURSAVR_STARS=<0..1>` sets the star density (default 0.5; the saver's
//!   own default is 0.3).
//! - `AURSAVR_STRIP=start,step,count[,seed[,horizon]]` writes one contact
//!   sheet (4 frames per row, in time order) instead of the still shots, so
//!   motion can be judged: `count` frames `step` seconds apart from `start`.
//!   `horizon` is 0 pines, 1 mountains, 2 flat, 3 forest, 4 lake.
//! - `AURSAVR_T0=<seconds>` is added to every still shot's time.
//! - `AURSAVR_CAMERA=x,y` sets the camera offset (default 0,0).
//! - `AURSAVR_PAN=<screen heights>` sets the pan along the landscape.
//! - `AURSAVR_NEAR=from,to,fade` sets the near land's stretch of ground and
//!   its fade between two (default 0,0,0, which holds the land still).
//! - `AURSAVR_CAMSPEED=<speed>` instead moves the camera, the pan and the near
//!   land's stretch as the saver does at that camera speed, from each frame's
//!   time.
//! - `AURSAVR_DATE=MM-DD` dresses the Realistic look for that day, and
//!   `AURSAVR_METEOR=1` puts a shooting star in the sky.
//! - `AURSAVR_MOON=<0..1>` hangs the moon at that phase (0 new, 0.25 first
//!   quarter, 0.5 full, 0.75 last quarter); without it there is none. The
//!   bench takes it too.
//! - `AURSAVR_OWL=1` puts an owl in the sky; `AURSAVR_DEER=1` or
//!   `AURSAVR_FOX=1` stands one on the near ground (at `AURSAVR_VISITOR_X`, a
//!   fraction of the width from the middle).
//! - `AURSAVR_MILKYWAY=1` lays the Milky Way across the sky and
//!   `AURSAVR_SATELLITE=<glow>` (0.65 is steady) puts a satellite in it.
//! - `AURSAVR_PLANETS=1` puts the two planets among the stars (clear of the
//!   moon if there is one).
//! - `AURSAVR_LOON=<y>[,<sunk>]` floats a loon on the lake's water (waterline
//!   at that height in screen heights, about 0.07 to 0.15; `sunk` 0 afloat to 1
//!   gone, which leaves its ring); `AURSAVR_LOON_X` places it.
//! - `AURSAVR_GEESE=1` puts a flock of geese in the sky (and `AURSAVR_DATE`
//!   in April or October lets them out on their own, now and then).
//! - `AURSAVR_SRGB=1` renders into an sRGB target, as the saver's surface may
//!   be, instead of a plain one (the colours differ a little between them).
//! - `AURSAVR_FIREWORKS=1` sets off three big firework bursts, caught young,
//!   half-way and fading.
//! - `AURSAVR_SNOW=<0..1>` lays that much snow and makes it snow heavily, the
//!   flakes moving with each frame's time.
//! - `AURSAVR_FIREFLIES=<0..1>` lets that many fireflies out, likewise moving.
//! - `AURSAVR_DETAIL=light|standard|rich` picks the Realistic detail level.
//! - `AURSAVR_TREES=simple|natural` picks the Realistic tree shape (default
//!   natural), `AURSAVR_TREELIGHT=off|soft|rich` how the aurora lights the land
//!   (default soft).

use aursavr::frame::budgeted_scale;
use aursavr::render::Renderer;
use aursavr::scene::{Dance, Detail, Horizon, Realism, SceneParams, TreeLight, TreeShape};
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out_dir = PathBuf::from(args.first().cloned().unwrap_or_else(|| ".".into()));
    let arg = |i: usize| args.get(i).and_then(|a| a.parse::<f32>().ok());
    // Zero, negative or NaN sizes become 1 (an `as` cast saturates to 0),
    // since a zero-sized texture would panic.
    let w = arg(1).map_or(1920, |v| v as u32).max(1);
    let h = arg(2).map_or(1080, |v| v as u32).max(1);
    let scale = budgeted_scale(arg(3).unwrap_or(0.5), (w, h));
    eprintln!("{w}x{h}, effective scale {scale:.3}");
    std::fs::create_dir_all(&out_dir).expect("create output dir");

    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        ..Default::default()
    }))
    .expect("no wgpu adapter");
    eprintln!("adapter: {}", adapter.get_info().name);
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("dump device"),
        required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
        ..Default::default()
    }))
    .expect("request_device failed");

    // The saver draws into whichever 8-bit format its surface offers first,
    // which is often an sRGB one: AURSAVR_SRGB=1 renders into that.
    let format = if std::env::var("AURSAVR_SRGB").as_deref() == Ok("1") {
        wgpu::TextureFormat::Rgba8UnormSrgb
    } else {
        wgpu::TextureFormat::Rgba8Unorm
    };
    let mut renderer = Renderer::new(&device, &queue, format);
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("dump target"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    // Rows are padded to the 256-byte copy alignment.
    let row_bytes = (w * 4).div_ceil(256) * 256;
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("dump readback"),
        size: u64::from(row_bytes) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let classic = aursavr::scene::scene_params(&aursavr::config::Config::default(), 0.0, 1).palette;
    let realism = if std::env::var("AURSAVR_REALISM").as_deref() == Ok("1") {
        Realism::Realistic
    } else {
        Realism::Efficient
    };
    let dance = match std::env::var("AURSAVR_DANCE").as_deref() {
        Ok("0") => Dance::Calm,
        Ok("2") => Dance::Substorm,
        _ => Dance::Rolling,
    };

    let intensity =
        std::env::var("AURSAVR_INTENSITY").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0);
    let star_density: f32 =
        std::env::var("AURSAVR_STARS").ok().and_then(|v| v.parse().ok()).unwrap_or(0.5);

    let camera = std::env::var("AURSAVR_CAMERA")
        .ok()
        .and_then(|v| {
            let (x, y) = v.split_once(',')?;
            Some([x.trim().parse().ok()?, y.trim().parse().ok()?])
        })
        .unwrap_or([0.0, 0.0]);

    let pan: f32 = std::env::var("AURSAVR_PAN").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
    let cam_speed: Option<f32> =
        std::env::var("AURSAVR_CAMSPEED").ok().and_then(|v| v.parse().ok());
    let near: [f32; 3] = std::env::var("AURSAVR_NEAR")
        .ok()
        .and_then(|v| {
            let mut it = v.split(',').map(|x| x.trim().parse::<f32>());
            Some([it.next()?.ok()?, it.next()?.ok()?, it.next()?.ok()?])
        })
        .unwrap_or([0.0; 3]);
    let tree_shape = match std::env::var("AURSAVR_TREES").as_deref() {
        Ok("simple") => TreeShape::Simple,
        _ => TreeShape::Natural,
    };
    let tree_light = match std::env::var("AURSAVR_TREELIGHT").as_deref() {
        Ok("off") => TreeLight::Off,
        Ok("rich") => TreeLight::Rich,
        _ => TreeLight::Soft,
    };
    let detail = match std::env::var("AURSAVR_DETAIL").as_deref() {
        Ok("light") => Detail::Light,
        Ok("rich") => Detail::Rich,
        _ => Detail::Standard,
    };

    let date = std::env::var("AURSAVR_DATE").ok().and_then(|v| aursavr::calendar::parse_date(&v));
    // AURSAVR_MOON=0..1 hangs the moon at that phase (0.5 is full); without
    // it there is none, so a dump is the same on any night.
    // AURSAVR_GEESE=1 puts a flock of seven mid-way across the sky.
    let forced_flock = std::env::var("AURSAVR_GEESE").as_deref() == Ok("1");
    // AURSAVR_SLEIGH=<progress> puts Father Christmas's sleigh that far
    // across the sky (0.5 is mid-way, heading right).
    let forced_sleigh: Option<f32> = std::env::var("AURSAVR_SLEIGH").ok().and_then(|v| v.parse().ok());
    // AURSAVR_OWL=1 puts an owl mid-way across the sky (geese win if both).
    let forced_owl = std::env::var("AURSAVR_OWL").as_deref() == Ok("1");
    // AURSAVR_DEER=1 or AURSAVR_FOX=1 stands one on the near ground, at
    // AURSAVR_VISITOR_X (a fraction of the width from the middle, default -0.15).
    // (AURSAVR_RABBIT=1 and AURSAVR_TURKEY=1 are the festivals' guests.)
    let on = |name: &str| std::env::var(name).as_deref() == Ok("1");
    let forced_beast = match (on("AURSAVR_DEER"), on("AURSAVR_FOX"), on("AURSAVR_RABBIT"), on("AURSAVR_TURKEY")) {
        (true, ..) => Some(aursavr::wildlife::Beast::Deer),
        (_, true, ..) => Some(aursavr::wildlife::Beast::Fox),
        (_, _, true, _) => Some(aursavr::wildlife::Beast::Rabbit),
        (_, _, _, true) => Some(aursavr::wildlife::Beast::Turkey),
        _ => None,
    };
    let visitor_x: f32 =
        std::env::var("AURSAVR_VISITOR_X").ok().and_then(|v| v.parse().ok()).unwrap_or(-0.15);
    // AURSAVR_LOON=<y>[,<sunk>] floats a loon on the lake at that height of
    // waterline (screen heights), at AURSAVR_LOON_X (default 0.1).
    let forced_loon: Option<(f32, f32)> = std::env::var("AURSAVR_LOON").ok().and_then(|v| {
        let mut it = v.split(',').map(|n| n.trim().parse::<f32>().ok());
        Some((it.next()??, it.next().flatten().unwrap_or(0.0)))
    });
    let loon_x: f32 =
        std::env::var("AURSAVR_LOON_X").ok().and_then(|v| v.parse().ok()).unwrap_or(0.1);
    // AURSAVR_PLANETS=1 puts the two planets among the stars.
    let forced_planets = std::env::var("AURSAVR_PLANETS").as_deref() == Ok("1");
    // AURSAVR_MILKYWAY=1 lays the Milky Way across the sky (dimmed by the
    // moon if AURSAVR_MOON hangs one); AURSAVR_SATELLITE=<glow> (0.65 is
    // steady) puts a satellite at (0.15, 0.6) in the sky.
    let forced_milky_way = std::env::var("AURSAVR_MILKYWAY").as_deref() == Ok("1");
    let forced_satellite = std::env::var("AURSAVR_SATELLITE").ok().and_then(|v| v.parse::<f32>().ok());
    let moon = std::env::var("AURSAVR_MOON").ok().and_then(|v| aursavr::calendar::parse_moon(&v));
    let forced_meteor = (std::env::var("AURSAVR_METEOR").as_deref() == Ok("1")).then_some(
        aursavr::meteor::Meteor {
            start: [-0.2, 0.82],
            dir: [0.8, -0.6],
            travel: 0.25,
            tail: 0.16,
            glow: 1.0,
        },
    );

    let forced_bursts = (std::env::var("AURSAVR_FIREWORKS").as_deref() == Ok("1")).then(|| {
        [([-0.28, 0.6], 0.2, [1.0, 0.62, 0.18]), ([0.02, 0.52], 0.45, [0.22, 1.0, 0.38]), ([0.27, 0.64], 0.7, [1.0, 0.18, 0.12])]
            .map(|(center, age, color)| {
                Some(aursavr::fireworks::Burst { center, radius: 0.11, age, color, seed: age })
            })
    });

    let forced_snow: Option<f32> =
        std::env::var("AURSAVR_SNOW").ok().and_then(|v| v.parse().ok());
    let forced_fireflies: Option<f32> =
        std::env::var("AURSAVR_FIREFLIES").ok().and_then(|v| v.parse().ok());

    let mut shoot = |horizon: Horizon, seed: u32, time: f32| -> Vec<u8> {
        let (camera, pan, near) = match cam_speed {
            Some(s) => {
                let n = aursavr::camera::foreground_stretch(time, s, seed);
                (
                    aursavr::camera::camera_offset(time, s, seed),
                    aursavr::camera::pan_offset(time, s, seed),
                    [n.from, n.to, n.fade],
                )
            }
            None => (camera, pan, near),
        };
        let mut params = SceneParams {
            realism,
            dance,
            detail,
            tree_shape,
            tree_light,
            time,
            seed,
            palette: classic,
            brightness: 1.0,
            intensity,
            star_density,
            horizon,
            camera,
            pan,
            near_from: near[0],
            near_to: near[1],
            near_fade: near[2],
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
        };
        aursavr::scene::decorate(&mut params, aursavr::scene::Occasions::Auto, date, time);
        aursavr::scene::add_moon(&mut params, true, moon);
        aursavr::scene::add_moon_look(&mut params, true, date);
        aursavr::scene::add_wildlife(&mut params, true, date, time);
        // Geese come out on their own with a date; an owl and the walkers fly
        // and walk all year, so a dump shows them only when asked.
        if params.flock.is_some_and(|f| f.owl) {
            params.flock = None;
        }
        params.visitor = None;
        params.loon = None;
        if let Some(beast) = forced_beast {
            params.visitor = Some(aursavr::wildlife::Visitor {
                beast,
                x: visitor_x,
                dir: 1.0,
                size: match beast {
                    aursavr::wildlife::Beast::Deer => 0.05,
                    aursavr::wildlife::Beast::Turkey => 0.042,
                    aursavr::wildlife::Beast::Rabbit => 0.03,
                    aursavr::wildlife::Beast::Fox => 0.024,
                },
                // (A rabbit is shown mid-hop.)
                gait: if beast == aursavr::wildlife::Beast::Rabbit { 0.25 } else { (time * 0.9).fract() },
            });
        }
        if forced_owl {
            params.flock = Some(aursavr::wildlife::Flock {
                y: 0.5,
                dir: 1.0,
                progress: 0.5,
                size: 0.047,
                count: 1,
                beat: (time * 1.5).fract(),
                owl: true,
                sleigh: false,
            });
        }
        if let Some((y, sunk)) = forced_loon {
            params.loon = Some(aursavr::wildlife::Loon {
                x: loon_x,
                y,
                dir: 1.0,
                size: 0.05,
                sunk,
                ring_x: loon_x,
                ring: if sunk > 0.0 { 0.3 } else { 2.0 },
            });
        }
        if forced_planets {
            aursavr::scene::add_planets(&mut params, true);
        }
        if forced_milky_way {
            aursavr::scene::add_milky_way(&mut params, true);
        }
        if let Some(glow) = forced_satellite {
            params.satellite = Some(aursavr::satellite::Satellite { place: [0.15, 0.6], glow });
        }
        if forced_flock {
            params.flock = Some(aursavr::wildlife::Flock {
                y: 0.7,
                dir: 1.0,
                progress: 0.5,
                size: 0.013,
                count: 7,
                beat: (time * 0.37).fract(),
                owl: false,
                sleigh: false,
            });
        }
        if let Some(progress) = forced_sleigh {
            params.flock = Some(aursavr::wildlife::Flock {
                y: 0.62,
                dir: 1.0,
                progress,
                size: 0.024,
                count: aursavr::wildlife::SLEIGH_TEAM,
                beat: (time * 2.0).fract(),
                owl: false,
                sleigh: true,
            });
        }
        if forced_meteor.is_some() {
            params.meteor = forced_meteor;
        }
        if let Some(lying) = forced_snow {
            (params.snow, params.snowfall) = (lying, 1.0);
            params.loop_clock = aursavr::snow::loop_clock(time);
        }
        if let Some(out) = forced_fireflies {
            params.fireflies = out;
            params.loop_clock = aursavr::snow::loop_clock(time);
        }
        if let Some(bursts) = forced_bursts {
            params.bursts = bursts;
        }
        let mut encoder =
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("dump") });
        renderer.render(&mut encoder, &view, (w, h), scale, &params);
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
                    bytes_per_row: Some(row_bytes),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        queue.submit([encoder.finish()]);
        readback.map_async(wgpu::MapMode::Read, .., |r| r.expect("map failed"));
        device.poll(wgpu::PollType::wait_indefinitely()).expect("poll failed");
        let padded = readback.get_mapped_range(..).expect("mapped range").to_vec();
        let pixels: Vec<u8> = padded
            .chunks(row_bytes as usize)
            .flat_map(|row| &row[..(w * 4) as usize])
            .copied()
            .collect();
        readback.unmap();
        pixels
    };

    if let Ok(strip) = std::env::var("AURSAVR_STRIP") {
        let v: Vec<f32> = strip.split(',').filter_map(|a| a.trim().parse().ok()).collect();
        let (start, step) = (v.first().copied().unwrap_or(0.0), v.get(1).copied().unwrap_or(2.0));
        let count = v.get(2).map_or(8, |c| *c as u32).max(1);
        let seed = v.get(3).map_or(1, |s| *s as u32);
        let horizon = match v.get(4).map(|h| *h as u32) {
            Some(1) => Horizon::Mountains,
            Some(2) => Horizon::Flat,
            Some(3) => Horizon::Forest,
            Some(4) => Horizon::Lake,
            _ => Horizon::Pines,
        };
        let cols = count.min(4);
        let rows = count.div_ceil(cols);
        let (sw, sh) = ((cols * w) as usize, (rows * h) as usize);
        let mut sheet = vec![0u8; sw * sh * 4];
        for i in 0..count {
            let frame = shoot(horizon, seed, start + step * i as f32);
            let (cx, cy) = ((i % cols * w) as usize, (i / cols * h) as usize);
            for y in 0..h as usize {
                let src = &frame[y * w as usize * 4..(y + 1) * w as usize * 4];
                let at = ((cy + y) * sw + cx) * 4;
                sheet[at..at + src.len()].copy_from_slice(src);
            }
        }
        let name = format!("strip_{dance:?}_s{seed}_t{start}_dt{step}.png").to_lowercase();
        write_png(&out_dir.join(name), sw as u32, sh as u32, &sheet);
        return;
    }

    let shots = [
        ("pines_s1_t10", Horizon::Pines, 1, 10.0),
        ("pines_s1_t40", Horizon::Pines, 1, 40.0),
        ("pines_s7_t10", Horizon::Pines, 7, 10.0),
        ("mountains_s2_t20", Horizon::Mountains, 2, 20.0),
        ("mountains_s9_t75", Horizon::Mountains, 9, 75.0),
        ("flat_s3_t5", Horizon::Flat, 3, 5.0),
        ("flat_s12_t300", Horizon::Flat, 12, 300.0),
        ("forest_s4_t30", Horizon::Forest, 4, 30.0),
        ("forest_s5_t120", Horizon::Forest, 5, 120.0),
        ("lake_s6_t15", Horizon::Lake, 6, 15.0),
        ("lake_s8_t200", Horizon::Lake, 8, 200.0),
    ];
    let t0: f32 = std::env::var("AURSAVR_T0").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
    for (name, horizon, seed, time) in shots {
        let pixels = shoot(horizon, seed, time + t0);
        write_png(&out_dir.join(format!("{name}.png")), w, h, &pixels);
    }
}

fn write_png(path: &std::path::Path, w: u32, h: u32, pixels: &[u8]) {
    let file = std::io::BufWriter::new(std::fs::File::create(path).expect("create png"));
    let mut enc = png::Encoder::new(file, w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().expect("png header").write_image_data(pixels).expect("png data");
    eprintln!("wrote {}", path.display());
}
