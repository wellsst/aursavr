//! Headless check of the settings window: runs the real settings UI through
//! egui and egui-wgpu (paint callback included) into an offscreen texture for
//! a few states and window sizes, and saves each as PNG.
//!
//! Usage: cargo run --example embed -- <output dir>

use aursavr::config::{Config, PaletteChoice};
use aursavr::install::{Installer, Registry};
use aursavr::install_ui::InstallPanel;
use aursavr::scene::Horizon;
use aursavr::settings::SettingsView;
use eframe::egui;
use eframe::egui_wgpu;
use std::path::PathBuf;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// Stands in for the registry, so the example changes nothing on the machine.
#[derive(Default)]
struct Memory(std::cell::RefCell<std::collections::BTreeMap<String, String>>);

impl Registry for Memory {
    fn get(&self, name: &str) -> Option<String> {
        self.0.borrow().get(name).cloned()
    }
    fn set(&self, name: &str, value: &str) -> std::io::Result<()> {
        self.0.borrow_mut().insert(name.into(), value.into());
        Ok(())
    }
    fn remove(&self, name: &str) -> std::io::Result<()> {
        self.0.borrow_mut().remove(name);
        Ok(())
    }
}

/// A banner that installs into a scratch folder.
fn banner(name: &str) -> InstallPanel {
    let dir = std::env::temp_dir().join(format!("aursavr-embed-{}-{name}", std::process::id()));
    let source = std::env::current_exe().expect("own path");
    InstallPanel::new(Installer::new(dir, source, Box::<Memory>::default())).without_warm_up()
}

/// One window state to render.
struct Scenario {
    name: &'static str,
    size: (u32, u32),
    view: SettingsView,
}

fn scenarios() -> Vec<Scenario> {
    // A save path that cannot be written, for the error status.
    let unwritable = std::env::temp_dir().join("aursavr-embed-nonexistent").join("\0bad");
    let custom = Config {
        palette: PaletteChoice::Custom([[255, 80, 80], [255, 200, 40], [80, 120, 255]]),
        horizon: Horizon::Mountains,
        ..Config::default()
    };
    let battery_off = Config { camera_enabled: false, battery_aware: false, ..Config::default() };
    let mut dirty = SettingsView::new(battery_off).with_save_path(unwritable);
    dirty.state.update(|c| c.brightness = 1.4);
    // Failing save: shows the error text in the status line.
    let mut failed = SettingsView::new(custom).with_save_path(std::env::temp_dir().join("\0bad"));
    failed.state.update(|c| c.speed = 2.0);
    let _ = failed.state.save(&std::env::temp_dir().join("\0bad").join("x"));
    vec![
        Scenario { name: "default", size: (900, 560), view: SettingsView::new(Config::default()) },
        Scenario {
            name: "install_offered",
            size: (900, 560),
            view: SettingsView::new(Config::default()).with_installer(banner("offered")),
        },
        Scenario {
            name: "install_done",
            size: (420, 520),
            view: {
                let mut panel = banner("done");
                panel.set_up();
                SettingsView::new(Config::default()).with_installer(panel)
            },
        },
        Scenario {
            name: "licences",
            size: (900, 560),
            view: SettingsView::new(Config::default())
                .with_installer(banner("licences").with_licences_open()),
        },
        Scenario { name: "unsaved_disabled", size: (900, 560), view: dirty },
        Scenario { name: "custom_palette", size: (900, 560), view: failed },
        Scenario { name: "narrow", size: (440, 760), view: SettingsView::new(custom) },
        Scenario {
            name: "narrow_min",
            size: (420, 520),
            view: SettingsView::new(Config::default()),
        },
    ]
}

fn main() {
    let out_dir = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| ".".into()));
    std::fs::create_dir_all(&out_dir).expect("create output dir");

    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        ..Default::default()
    }))
    .expect("no wgpu adapter");
    eprintln!("adapter: {}", adapter.get_info().name);
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("embed device"),
        required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
        ..Default::default()
    }))
    .expect("request_device failed");

    let mut egui_renderer =
        egui_wgpu::Renderer::new(&device, FORMAT, egui_wgpu::RendererOptions::default());
    SettingsView::install_preview(&device, &queue, FORMAT, &mut egui_renderer.callback_resources);

    for Scenario { name, size: (w, h), mut view } in scenarios() {
        let ctx = egui::Context::default();
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("embed target"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let target = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let padded_row = (w * 4).div_ceil(256) * 256;
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("embed readback"),
            size: u64::from(padded_row * h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        // Several passes: egui sizes grids and panels from the previous frame.
        let mut frames: Vec<Vec<u8>> = Vec::new();
        for pass_no in 0..4 {
            if pass_no == 3 {
                std::thread::sleep(std::time::Duration::from_millis(1000));
            }
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(w as f32, h as f32),
                )),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                view.ui(ui);
            });
            let shapes = std::mem::take(&mut output.shapes);
            let jobs = ctx.tessellate(shapes, output.pixels_per_point);
            let screen = egui_wgpu::ScreenDescriptor {
                size_in_pixels: [w, h],
                pixels_per_point: output.pixels_per_point,
            };
            for (id, deltas) in &output.textures_delta.set {
                for delta in deltas {
                    egui_renderer.update_texture(&device, &queue, *id, delta);
                }
            }
            let mut encoder = device.create_command_encoder(&Default::default());
            let user_bufs =
                egui_renderer.update_buffers(&device, &queue, &mut encoder, &jobs, &screen);
            {
                let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("egui"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &target,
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
                egui_renderer.render(&mut pass.forget_lifetime(), &jobs, &screen);
            }
            encoder.copy_texture_to_buffer(
                texture.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &readback,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(padded_row),
                        rows_per_image: Some(h),
                    },
                },
                wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            );
            queue.submit(user_bufs.into_iter().chain([encoder.finish()]));
            for id in &output.textures_delta.free {
                egui_renderer.free_texture(id);
            }
            output.textures_delta.clear(); // all applied above

            readback.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map failed"));
            device.poll(wgpu::PollType::wait_indefinitely()).expect("poll failed");
            let mut pixels = Vec::with_capacity((w * 4 * h) as usize);
            {
                let data = readback.get_mapped_range(..).expect("mapped range");
                for row in data.chunks(padded_row as usize) {
                    pixels.extend_from_slice(&row[..(w * 4) as usize]);
                }
            }
            readback.unmap();
            frames.push(pixels);
        }

        let pixels = frames.last().expect("rendered at least one frame");
        let path = out_dir.join(format!("embed_{name}.png"));
        let file = std::fs::File::create(&path).expect("create png");
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().expect("png header").write_image_data(pixels).expect("png data");
        let changed = frames[2].iter().zip(&frames[3]).filter(|(a, b)| a != b).count();
        eprintln!("wrote {} ({changed} bytes changed over 1 s)", path.display());
    }
}
