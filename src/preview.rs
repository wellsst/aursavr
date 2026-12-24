//! The `/p <hwnd>` preview: the aurora drawn into a child window of the
//! little monitor in the Windows Screen Saver Settings dialog.
//!
//! It uses the same [`Renderer`] as the full-screen saver, just cheaply:
//! the scene at half resolution (a quarter of the pixels) and 15 fps. It
//! exits when the parent window goes away (our child gets `WM_DESTROY`, or
//! `IsWindow(parent)` fails).

use crate::config::Config;
use crate::frame::{
    frame_interval, is_supported_format, surface_action, surface_size, try_configure, SurfaceAction,
    SurfaceState,
};
use crate::render::Renderer;
use crate::calendar;
use crate::scene::{decorate, scene_params};
use std::num::NonZeroIsize;
use std::sync::Arc;
use std::time::Instant;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, IsWindow};
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::raw_window_handle::{RawWindowHandle, Win32WindowHandle};
use winit::window::{Window, WindowId};

/// The preview pane is about 150x110 pixels; half of that in each direction
/// is plenty.
pub const PREVIEW_SCALE: f32 = 0.5;
pub const PREVIEW_FPS: u32 = 15;
const PREVIEW_SEED: u32 = 1;

type Error = Box<dyn std::error::Error>;

/// Runs the preview inside `parent_hwnd` until that window is destroyed.
pub fn run_preview(parent_hwnd: isize) -> Result<(), Error> {
    let parent = NonZeroIsize::new(parent_hwnd).ok_or("/p needs a non-zero window handle")?;
    if !parent_alive(parent) {
        return Err(format!("/p window handle {parent_hwnd} is not a window").into());
    }
    let cfg = Config::load();
    let event_loop = EventLoop::new()?;
    let mut app = PreviewApp {
        parent,
        cfg,
        start: Instant::now(),
        next_frame: Instant::now(),
        state: None,
        error: None,
    };
    event_loop.run_app(&mut app)?;
    match app.error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

fn parent_alive(parent: NonZeroIsize) -> bool {
    // SAFETY: IsWindow accepts any value and only reports whether it names a window.
    unsafe { IsWindow(Some(hwnd(parent))).as_bool() }
}

/// The parent's client area in pixels, at least 1x1.
fn parent_client_size(parent: NonZeroIsize) -> Option<PhysicalSize<u32>> {
    let mut rect = RECT::default();
    // SAFETY: `rect` is a valid out pointer; a stale handle just returns an error.
    unsafe { GetClientRect(hwnd(parent), &mut rect) }.ok()?;
    let w = (rect.right - rect.left).max(1) as u32;
    let h = (rect.bottom - rect.top).max(1) as u32;
    Some(PhysicalSize::new(w, h))
}

fn hwnd(h: NonZeroIsize) -> HWND {
    HWND(h.get() as *mut core::ffi::c_void)
}

struct Gpu {
    // Field order matters for drop: the surface goes before the window.
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
    window: Arc<Window>,
    /// Consecutive frames the surface failed.
    failures: u32,
}

struct PreviewApp {
    parent: NonZeroIsize,
    cfg: Config,
    start: Instant,
    next_frame: Instant,
    state: Option<Gpu>,
    error: Option<Error>,
}

impl PreviewApp {
    fn fail(&mut self, event_loop: &ActiveEventLoop, e: Error) {
        self.error.get_or_insert(e);
        event_loop.exit();
    }

    fn create(&self, event_loop: &ActiveEventLoop) -> Result<Gpu, Error> {
        let size = parent_client_size(self.parent).ok_or("cannot read the parent window size")?;
        let handle = RawWindowHandle::Win32(Win32WindowHandle::new(self.parent));
        let attrs = Window::default_attributes()
            .with_title("aursavr preview")
            .with_decorations(false)
            .with_resizable(false)
            .with_active(false)
            .with_position(PhysicalPosition::new(0, 0))
            .with_inner_size(size);
        // SAFETY: `parent` was checked with IsWindow just before; if it dies
        // later, our child is destroyed with it and we exit.
        let attrs = unsafe { attrs.with_parent_window(Some(handle)) };
        let window = Arc::new(event_loop.create_window(attrs)?);

        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = instance.create_surface(window.clone())?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: Some(&surface),
            ..Default::default()
        }))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("preview device"),
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        }))?;

        let caps = surface.get_capabilities(&adapter);
        // The renderer supports 8-bit UNORM (or UNORM-sRGB) targets only.
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| is_supported_format(*f))
            .ok_or("no 8-bit surface format for the preview")?;
        let inner = window.inner_size();
        let mut config = surface
            .get_default_config(&adapter, inner.width.max(1), inner.height.max(1))
            .ok_or("surface is not supported by the adapter")?;
        config.format = format;
        config.present_mode = wgpu::PresentMode::Fifo;
        try_configure(&device, &surface, &config)?;
        let renderer = Renderer::new(&device, &queue, format);
        Ok(Gpu { surface, config, device, queue, renderer, window, failures: 0 })
    }

    fn draw(&mut self, event_loop: &ActiveEventLoop) {
        let Some(gpu) = self.state.as_mut() else { return };
        let (texture, state) = match gpu.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) => (Some(t), SurfaceState::Ready),
            wgpu::CurrentSurfaceTexture::Suboptimal(t) => (Some(t), SurfaceState::Suboptimal),
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                (None, SurfaceState::Busy)
            }
            wgpu::CurrentSurfaceTexture::Outdated => (None, SurfaceState::Outdated),
            wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Validation => {
                (None, SurfaceState::Lost)
            }
        };
        let inner = gpu.window.inner_size();
        let size = surface_size(inner.width, inner.height);
        let size_changed = size != (gpu.config.width, gpu.config.height);
        let action = surface_action(state, size_changed, gpu.failures);
        if matches!(action, SurfaceAction::Reconfigure | SurfaceAction::PresentThenReconfigure) {
            // Rebuild at the window's current size, never a stale one.
            (gpu.config.width, gpu.config.height) = size;
        }
        let frame = match (action, texture) {
            (SurfaceAction::Present | SurfaceAction::PresentThenReconfigure, Some(t)) => t,
            (SurfaceAction::Reconfigure, _) => {
                gpu.failures += 1;
                if try_configure(&gpu.device, &gpu.surface, &gpu.config).is_err() {
                    event_loop.exit();
                }
                return;
            }
            // Lost: the window is most likely gone with its parent.
            (SurfaceAction::Recreate | SurfaceAction::GiveUp, _) => {
                event_loop.exit();
                return;
            }
            _ => return,
        };
        gpu.failures = 0;
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let t = self.start.elapsed().as_secs_f32();
        let mut params = scene_params(&self.cfg, t, PREVIEW_SEED);
        decorate(&mut params, self.cfg.occasions, calendar::today(), t);
        crate::scene::add_moon(&mut params, self.cfg.moon, calendar::today_moon());
        crate::scene::add_moon_look(&mut params, self.cfg.moon, calendar::today());
        crate::scene::add_planets(&mut params, self.cfg.planets);
        crate::scene::add_milky_way(&mut params, self.cfg.milky_way);
        crate::scene::add_satellites(&mut params, self.cfg.satellites, t);
        crate::scene::add_wildlife(&mut params, self.cfg.wildlife, calendar::today(), t);
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("preview") });
        let size = (gpu.config.width, gpu.config.height);
        gpu.renderer.render(&mut encoder, &view, size, PREVIEW_SCALE, &params);
        gpu.queue.submit([encoder.finish()]);
        gpu.window.pre_present_notify();
        gpu.queue.present(frame);
        if action == SurfaceAction::PresentThenReconfigure
            && try_configure(&gpu.device, &gpu.surface, &gpu.config).is_err()
        {
            event_loop.exit();
        }
    }

    fn resize(&mut self, size: PhysicalSize<u32>) {
        if let Some(gpu) = self.state.as_mut() {
            if size.width > 0 && size.height > 0 {
                gpu.config.width = size.width;
                gpu.config.height = size.height;
                if try_configure(&gpu.device, &gpu.surface, &gpu.config).is_err() {
                    // Don't draw to a surface whose configure failed.
                    self.state = None;
                }
            }
        }
    }
}

impl ApplicationHandler for PreviewApp {
    fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) {
        if let StartCause::ResumeTimeReached { .. } = cause {
            if !parent_alive(self.parent) {
                event_loop.exit();
                return;
            }
            if let Some(gpu) = &self.state {
                // Follow the parent if it is resized.
                if let Some(size) = parent_client_size(self.parent) {
                    if size != gpu.window.inner_size() {
                        let _ = gpu.window.request_inner_size(size);
                    }
                }
                gpu.window.request_redraw();
            }
        }
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_none() {
            match self.create(event_loop) {
                Ok(gpu) => {
                    gpu.window.request_redraw();
                    self.state = Some(gpu);
                }
                Err(e) => self.fail(event_loop, e),
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested | WindowEvent::Destroyed => event_loop.exit(),
            WindowEvent::Resized(size) => self.resize(size),
            WindowEvent::RedrawRequested => self.draw(event_loop),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        if self.next_frame <= now {
            self.next_frame += frame_interval(PREVIEW_FPS);
            if self.next_frame <= now {
                // Fell behind (e.g. the machine slept): don't try to catch up.
                self.next_frame = now + frame_interval(PREVIEW_FPS);
            }
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_frame));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_handle_is_rejected() {
        assert!(run_preview(0).is_err());
    }

    #[test]
    fn handle_that_is_not_a_window_is_rejected() {
        assert!(run_preview(1).is_err());
    }
}
