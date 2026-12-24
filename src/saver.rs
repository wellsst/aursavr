//! The `/s` full-screen runner: one borderless, topmost, full-screen
//! window per monitor, each with its own aurora seed, surface and
//! [`Renderer`] on one shared wgpu device. With `blank_secondary`, the
//! non-primary monitors get a black window and no GPU work at all.
//!
//! Frames are paced by one shared tick (`ControlFlow::WaitUntil`) at the
//! battery-aware profile's rate, re-checked about every 10 s. Any key, mouse
//! button, wheel, touch, or a mouse move of more than 10 px after the first
//! 500 ms ends it. If the GPU cannot be used at all (or only a software
//! adapter is available), the windows are painted black with GDI and still
//! exit on input; the reason goes to `aursavr.log`.
//!
//! The renderers are built on a second thread, because a cold shader build
//! takes many seconds: until they arrive the screens are black and input
//! still ends the saver. Exiting does not wait for the build.

pub use crate::frame::frame_interval;

use crate::config::Config;
use crate::frame::{
    advance_clock, budgeted_scale, is_supported_format, scene_time, surface_action, surface_size,
    try_configure, SurfaceAction, SurfaceState,
};
use crate::log::log_line;
use crate::power::{effective_profile, on_battery, Profile};
use crate::render::Renderer;
use crate::calendar;
use crate::scene::{decorate, scene_params};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    FillRect, GetDC, GetMonitorInfoW, GetStockObject, ReleaseDC, BLACK_BRUSH, HBRUSH, HMONITOR,
    MONITORINFO,
};
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{ElementState, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::monitor::MonitorHandle;
use winit::platform::windows::{MonitorHandleExtWindows, WindowAttributesExtWindows};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Fullscreen, Window, WindowId, WindowLevel};

type Error = Box<dyn std::error::Error>;

/// How often the power source is re-checked.
const POWER_CHECK_INTERVAL: Duration = Duration::from_secs(10);

/// Mouse movement is ignored for this long after launch: Windows sends a
/// move when the windows appear, and the hand may still be on the mouse.
const MOUSE_GRACE_MS: u64 = 500;
/// The cursor must move further than this (in physical pixels) to exit.
const MOUSE_EXIT_DISTANCE: f64 = 10.0;

/// Whether the cursor moving from `start` to `now`, `elapsed_ms` after
/// launch, should end the saver: never within the first 500 ms; afterwards
/// when the straight-line distance is more than 10 px.
pub fn should_exit_on_mouse(start: (f64, f64), now: (f64, f64), elapsed_ms: u64) -> bool {
    if elapsed_ms < MOUSE_GRACE_MS {
        return false;
    }
    let distance = (now.0 - start.0).hypot(now.1 - start.1);
    distance > MOUSE_EXIT_DISTANCE
}

/// Seed for the monitor at `index`. Different for every index within one
/// launch (an odd multiplier is a bijection on u32), and varied per launch.
pub fn monitor_seed(launch: u32, index: u32) -> u32 {
    launch.wrapping_add(index.wrapping_mul(0x9E37_79B9))
}

/// A monitor's desktop rectangle as `GetMonitorInfoW` reports it:
/// (left, top, right, bottom) in physical pixels.
pub type MonitorRect = (i32, i32, i32, i32);

/// Whether a monitor can be covered: its info query succeeded (`Some`) and
/// the rectangle has a positive area.
pub fn monitor_usable(rect: Option<MonitorRect>) -> bool {
    rect.is_some_and(|(left, top, right, bottom)| right > left && bottom > top)
}

/// The monitors to open a window on, in order: those with a usable rect.
/// When none is usable the result is `[None]`: one window made full screen
/// on the monitor nearest to it, so the desktop is still covered.
pub fn screen_targets<T>(monitors: Vec<(T, Option<MonitorRect>)>) -> Vec<Option<T>> {
    let kept: Vec<Option<T>> = monitors
        .into_iter()
        .filter(|(_, rect)| monitor_usable(*rect))
        .map(|(m, _)| Some(m))
        .collect();
    if kept.is_empty() {
        vec![None]
    } else {
        kept
    }
}

/// The monitor's rectangle, or `None` if Windows no longer knows the handle
/// (a display asleep or mid-wake). winit's `MonitorHandle::size` unwraps
/// this same query, so a full-screen request on such a handle would panic.
fn monitor_rect(monitor: &MonitorHandle) -> Option<MonitorRect> {
    let hmonitor = HMONITOR(monitor.hmonitor() as *mut core::ffi::c_void);
    let mut info =
        MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: `info` is a valid, correctly sized out structure; an invalid
    // handle just makes the call return FALSE.
    let ok = unsafe { GetMonitorInfoW(hmonitor, &mut info) }.as_bool();
    ok.then(|| {
        let r = info.rcMonitor;
        (r.left, r.top, r.right, r.bottom)
    })
}

/// Whether the saver renders on an adapter of this type. A CPU (software)
/// adapter, such as WARP over Remote Desktop, would burn a core or more at
/// full frame rate, so the screens stay black instead.
pub fn adapter_usable(device_type: wgpu::DeviceType) -> bool {
    device_type != wgpu::DeviceType::Cpu
}

/// Runs the saver until input or a close request. Returns `Err` only if the
/// windows themselves cannot be created; GPU trouble gives black screens.
pub fn run(cfg: Config) -> Result<(), Error> {
    run_on(cfg, false)
}

/// Runs the saver for the settings window's full-screen preview: as [`run`],
/// but as if on mains power, so the preview shows the look being edited and
/// not the cheaper one a laptop on battery would fall back to.
pub fn try_out(cfg: Config) -> Result<(), Error> {
    run_on(cfg, true)
}

fn run_on(cfg: Config, ignore_battery: bool) -> Result<(), Error> {
    let event_loop = EventLoop::<Built>::with_user_event().build()?;
    let now = Instant::now();
    let mut app = SaverApp {
        proxy: event_loop.create_proxy(),
        profile: effective_profile(&cfg, !ignore_battery && on_battery()),
        ignore_battery,
        cfg,
        launch: now,
        last_tick: now,
        next_frame: now,
        next_power_check: now + POWER_CHECK_INTERVAL,
        clock: 0.0,
        mouse_start: None,
        screens: Vec::new(),
        gpu: None,
        error: None,
        frames: 0,
    };
    event_loop.run_app(&mut app)?;
    // Diagnostics only: there is no console in a release build.
    let secs = app.launch.elapsed().as_secs_f64();
    eprintln!("aursavr: {} frames presented in {secs:.1} s", app.frames);
    match app.error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// The device shared by every rendered screen.
struct SharedGpu {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    /// Set by the device's error and device-lost callbacks.
    failed: Arc<AtomicBool>,
}

/// GPU state of one rendered screen.
struct ScreenGpu {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    renderer: Renderer,
    failures: u32,
}

/// A screen's surface, left unconfigured (so GDI can still paint its window)
/// until its renderer is built.
struct Pending {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
}

/// What the build thread sends back: a renderer for each screen index.
type Built = Vec<(usize, Renderer)>;

struct Screen {
    // Field order matters for drop: the surfaces go before the window.
    gpu: Option<ScreenGpu>,
    pending: Option<Pending>,
    window: Arc<Window>,
    seed: u32,
}

struct SaverApp {
    /// Lets the build thread hand its renderers back to the event loop.
    proxy: EventLoopProxy<Built>,
    cfg: Config,
    /// True for the settings window's preview: the battery is never looked at.
    ignore_battery: bool,
    profile: Profile,
    launch: Instant,
    last_tick: Instant,
    next_frame: Instant,
    next_power_check: Instant,
    /// Monotonic animation seconds; narrowed to f32 only for `scene_params`.
    clock: f64,
    /// Cursor position (desktop pixels) at the first `CursorMoved`.
    mouse_start: Option<(f64, f64)>,
    // Screens (and their surfaces) drop before the shared device.
    screens: Vec<Screen>,
    gpu: Option<SharedGpu>,
    error: Option<Error>,
    /// Frames presented, over all screens.
    frames: u64,
}

/// Runs `work` on its own thread and hands the result to `deliver`, returning
/// at once. A thread that owns windows must not do slow work: after 5 s
/// without handling messages Windows calls them "not responding", and input
/// waits until the work ends.
fn in_background<T: 'static>(
    work: impl FnOnce() -> T + Send + 'static,
    deliver: impl FnOnce(T) + Send + 'static,
) -> std::io::Result<std::thread::JoinHandle<()>> {
    std::thread::Builder::new()
        .name("aursavr-build".into())
        .spawn(move || deliver(work()))
}

/// Seconds since the epoch folded to 32 bits, so each launch looks different.
fn launch_value() -> u32 {
    let d = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    (d.as_secs() as u32) ^ d.subsec_nanos().rotate_left(16)
}

impl SaverApp {
    fn create_windows(&mut self, event_loop: &ActiveEventLoop) -> Result<(), Error> {
        // A display that is asleep or waking can leave a stale handle in the
        // list; winit panics if asked to go full screen on one, so drop those.
        // With none left (or no list at all), one window covers the monitor
        // nearest to it (`Borderless(None)`, always a valid monitor).
        let all: Vec<(MonitorHandle, Option<MonitorRect>)> = event_loop
            .available_monitors()
            .map(|m| {
                let rect = monitor_rect(&m);
                (m, rect)
            })
            .collect();
        let skipped = all.iter().filter(|(_, r)| !monitor_usable(*r)).count();
        if skipped > 0 {
            log_line(&format!("aursavr: skipped {skipped} monitor(s) Windows no longer recognises"));
        }
        let targets = screen_targets(all);
        let primary = event_loop.primary_monitor();
        let primary_index = targets.iter().position(|m| m.is_some() && *m == primary).unwrap_or(0);
        let launch = launch_value();

        let mut rendered = Vec::new();
        for (i, monitor) in targets.into_iter().enumerate() {
            let Some(window) = open_window(event_loop, monitor)? else { continue };
            let render = !(self.cfg.blank_secondary && i != primary_index);
            rendered.push(render);
            let seed = monitor_seed(launch, i as u32);
            self.screens.push(Screen { gpu: None, pending: None, window, seed });
        }
        if self.screens.is_empty() {
            // Every monitor vanished between the check and its window.
            if let Some(window) = open_window(event_loop, None)? {
                rendered.push(true);
                let seed = monitor_seed(launch, 0);
                self.screens.push(Screen { gpu: None, pending: None, window, seed });
            }
        }
        // No `focus_window()` either: it injects the same fake Alt press.

        if rendered.iter().any(|&r| r) {
            if let Err(e) = self.init_gpu(&rendered) {
                log_line(&format!("aursavr: GPU unavailable, showing black screens: {e}"));
                self.drop_gpu();
            }
        }
        for screen in &self.screens {
            screen.window.request_redraw();
        }
        Ok(())
    }

    /// Creates the shared device and a surface for each screen marked in
    /// `rendered`, then starts building their renderers. A screen whose
    /// surface fails just stays black.
    fn init_gpu(&mut self, rendered: &[bool]) -> Result<(), Error> {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let mut surfaces: Vec<Option<wgpu::Surface<'static>>> = Vec::new();
        for (screen, &render) in self.screens.iter().zip(rendered) {
            surfaces.push(if render {
                match instance.create_surface(screen.window.clone()) {
                    Ok(s) => Some(s),
                    Err(e) => {
                        log_line(&format!("aursavr: cannot create a surface: {e}"));
                        None
                    }
                }
            } else {
                None
            });
        }
        let compatible = surfaces.iter().flatten().next().ok_or("no surface could be created")?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: Some(compatible),
            ..Default::default()
        }))?;
        let adapter_info = adapter.get_info();
        if !adapter_usable(adapter_info.device_type) {
            return Err(format!(
                "only a software renderer is available ({}, {:?})",
                adapter_info.name, adapter_info.backend
            )
            .into());
        }
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                label: Some("saver device"),
                required_limits:
                    wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
                ..Default::default()
            }))?;

        // wgpu's default handler panics; instead note the failure and go black.
        let failed = Arc::new(AtomicBool::new(false));
        let flag = failed.clone();
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
            if !flag.swap(true, Ordering::Relaxed) {
                log_line(&format!("aursavr: GPU error, going black: {e}"));
            }
        }));
        let flag = failed.clone();
        device.set_device_lost_callback(move |reason, msg| {
            flag.store(true, Ordering::Relaxed);
            // `Destroyed` is a deliberate teardown, not a failure worth logging.
            if reason == wgpu::DeviceLostReason::Unknown {
                log_line(&format!("aursavr: GPU device lost: {msg}"));
            }
        });

        let shared = SharedGpu { instance, adapter, device, queue, failed };
        for (screen, surface) in self.screens.iter_mut().zip(surfaces) {
            let Some(surface) = surface else { continue };
            match prepare(&shared, &surface, &screen.window) {
                Ok(config) => screen.pending = Some(Pending { surface, config }),
                Err(e) => log_line(&format!("aursavr: cannot use a surface: {e}")),
            }
        }
        let info = shared.adapter.get_info();
        let wanted: Vec<(usize, wgpu::TextureFormat)> = self
            .screens
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.pending.as_ref().map(|p| (i, p.config.format)))
            .collect();
        let rendering = wanted.len();
        let format = wanted.first().map(|&(_, format)| format);
        eprintln!(
            "aursavr: {} screen(s), {rendering} rendered, on {} ({:?}, {format:?}), {} fps, scale {}, realism {:?}, dance {:?}",
            self.screens.len(),
            info.name,
            info.backend,
            self.profile.fps,
            self.profile.render_scale,
            self.profile.realism,
            self.cfg.dance
        );
        let (device, queue) = (shared.device.clone(), shared.queue.clone());
        let proxy = self.proxy.clone();
        // Not joined: if the saver ends first, the process just ends.
        in_background(
            move || {
                wanted
                    .into_iter()
                    .map(|(i, format)| (i, Renderer::new(&device, &queue, format)))
                    .collect::<Built>()
            },
            // Fails only when the event loop has already ended.
            move |built| drop(proxy.send_event(built)),
        )?;
        self.gpu = Some(shared);
        Ok(())
    }

    /// Takes the built renderers: configures each waiting surface and starts
    /// drawing on it.
    fn start_rendering(&mut self, built: Built) {
        let Some(shared) = self.gpu.as_ref() else {
            return;
        };
        if shared.failed.load(Ordering::Relaxed) {
            log_line("aursavr: the GPU device failed or was lost; showing black screens");
            self.drop_gpu();
            return;
        }
        for (index, renderer) in built {
            let screen = &mut self.screens[index];
            let Some(Pending { surface, mut config }) = screen.pending.take() else { continue };
            let inner = screen.window.inner_size();
            (config.width, config.height) = surface_size(inner.width, inner.height);
            match try_configure(&shared.device, &surface, &config) {
                Ok(()) => {
                    screen.gpu = Some(ScreenGpu { surface, config, renderer, failures: 0 })
                }
                Err(e) => log_line(&format!("aursavr: cannot use a surface: {e}")),
            }
            screen.window.request_redraw();
        }
        // The animation starts now, not when the windows came up.
        self.last_tick = Instant::now();
        self.next_frame = self.last_tick;
    }

    /// Drops all GPU state; every screen is painted black from now on.
    fn drop_gpu(&mut self) {
        for screen in &mut self.screens {
            screen.pending = None;
            if screen.gpu.take().is_some() {
                screen.window.request_redraw();
            }
        }
        self.gpu = None;
    }

    fn any_rendering(&self) -> bool {
        self.screens.iter().any(|s| s.gpu.is_some())
    }

    /// One frame tick: power check, clock step, redraw requests.
    fn tick(&mut self) {
        let now = Instant::now();
        if self.gpu.as_ref().is_some_and(|g| g.failed.load(Ordering::Relaxed)) {
            log_line("aursavr: the GPU device failed or was lost; showing black screens");
            self.drop_gpu();
        }
        if now >= self.next_power_check {
            self.profile = effective_profile(&self.cfg, !self.ignore_battery && on_battery());
            self.next_power_check = now + POWER_CHECK_INTERVAL;
        }
        self.clock = advance_clock(self.clock, now.duration_since(self.last_tick));
        self.last_tick = now;
        for screen in &self.screens {
            if screen.gpu.is_some() {
                screen.window.request_redraw();
            }
        }
    }

    fn draw(&mut self, id: WindowId) {
        let Some(index) = self.screens.iter().position(|s| s.window.id() == id) else {
            return;
        };
        let Some(shared) = self.gpu.as_ref() else {
            paint_black(&self.screens[index].window);
            return;
        };
        let screen = &mut self.screens[index];
        let Some(gpu) = screen.gpu.as_mut() else {
            paint_black(&screen.window);
            return;
        };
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
        let inner = screen.window.inner_size();
        let size = surface_size(inner.width, inner.height);
        let size_changed = size != (gpu.config.width, gpu.config.height);
        let action = surface_action(state, size_changed, gpu.failures);
        // Any rebuild uses the window's current size, never a stale one.
        if matches!(
            action,
            SurfaceAction::Reconfigure
                | SurfaceAction::Recreate
                | SurfaceAction::PresentThenReconfigure
        ) {
            (gpu.config.width, gpu.config.height) = size;
        }
        let frame = match (action, texture) {
            (SurfaceAction::Present | SurfaceAction::PresentThenReconfigure, Some(t)) => t,
            (SurfaceAction::Reconfigure, _) => {
                gpu.failures += 1;
                if try_configure(&shared.device, &gpu.surface, &gpu.config).is_err() {
                    give_up(screen);
                }
                return;
            }
            (SurfaceAction::Recreate, _) => {
                gpu.failures += 1;
                let recreated = match shared.instance.create_surface(screen.window.clone()) {
                    Ok(surface) => {
                        gpu.surface = surface;
                        try_configure(&shared.device, &gpu.surface, &gpu.config).is_ok()
                    }
                    Err(_) => false,
                };
                if !recreated {
                    give_up(screen);
                }
                return;
            }
            (SurfaceAction::GiveUp, _) => {
                give_up(screen);
                return;
            }
            _ => return,
        };
        gpu.failures = 0;
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let cfg = Config { realism: self.profile.realism, ..self.cfg };
        let t = scene_time(self.clock);
        let mut params = scene_params(&cfg, t, screen.seed);
        // The date is read each frame, so a long run follows midnight.
        decorate(&mut params, cfg.occasions, calendar::today(), t);
        crate::scene::add_moon(&mut params, cfg.moon, calendar::today_moon());
        crate::scene::add_moon_look(&mut params, cfg.moon, calendar::today());
        crate::scene::add_planets(&mut params, cfg.planets);
        crate::scene::add_milky_way(&mut params, cfg.milky_way);
        crate::scene::add_satellites(&mut params, cfg.satellites, t);
        crate::scene::add_wildlife(&mut params, cfg.wildlife, calendar::today(), t);
        let mut encoder = shared
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("saver") });
        let size = (gpu.config.width, gpu.config.height);
        let scale = budgeted_scale(self.profile.render_scale, size);
        gpu.renderer.render(&mut encoder, &view, size, scale, &params);
        shared.queue.submit([encoder.finish()]);
        screen.window.pre_present_notify();
        shared.queue.present(frame);
        self.frames += 1;
        if action == SurfaceAction::PresentThenReconfigure
            && try_configure(&shared.device, &gpu.surface, &gpu.config).is_err()
        {
            give_up(screen);
        }
    }

    fn resize(&mut self, id: WindowId, size: PhysicalSize<u32>) {
        let Some(shared) = self.gpu.as_ref() else {
            return;
        };
        let Some(screen) = self.screens.iter_mut().find(|s| s.window.id() == id) else {
            return;
        };
        if let Some(gpu) = screen.gpu.as_mut() {
            if size.width > 0 && size.height > 0 {
                gpu.config.width = size.width;
                gpu.config.height = size.height;
                if try_configure(&shared.device, &gpu.surface, &gpu.config).is_err() {
                    give_up(screen);
                }
            }
        }
    }

    /// Cursor position in desktop pixels, so moves across monitors compare.
    fn mouse_moved(&mut self, event_loop: &ActiveEventLoop, id: WindowId, x: f64, y: f64) {
        let origin = self
            .screens
            .iter()
            .find(|s| s.window.id() == id)
            .and_then(|s| s.window.inner_position().ok())
            .map_or((0.0, 0.0), |p| (f64::from(p.x), f64::from(p.y)));
        let now = (x + origin.0, y + origin.1);
        match self.mouse_start {
            None => self.mouse_start = Some(now),
            Some(start) => {
                let elapsed = u64::try_from(self.launch.elapsed().as_millis()).unwrap_or(u64::MAX);
                if should_exit_on_mouse(start, now, elapsed) {
                    eprintln!("aursavr: mouse moved from {start:?} to {now:?} at {elapsed} ms");
                    quit(event_loop, "mouse move");
                }
            }
        }
    }
}

/// Opens one hidden saver window and makes it full screen on `monitor`
/// (`None`: the monitor nearest the window), then shows it painted black.
/// Returns `Ok(None)` if the monitor stopped being valid since it was
/// listed; the window is then dropped (closed) without going full screen.
fn open_window(
    event_loop: &ActiveEventLoop,
    monitor: Option<MonitorHandle>,
) -> Result<Option<Arc<Window>>, Error> {
    let attrs = Window::default_attributes()
        .with_title("aursavr")
        .with_decorations(false)
        .with_resizable(false)
        .with_visible(false)
        .with_window_level(WindowLevel::AlwaysOnTop)
        .with_skip_taskbar(true);
    let window = Arc::new(event_loop.create_window(attrs)?);
    // Checked again just before use: creating the window takes time, and
    // winit's full-screen code unwraps this monitor's info. A tiny window
    // between this check and that call remains; it cannot be closed from here.
    if let Some(m) = &monitor {
        if !monitor_usable(monitor_rect(m)) {
            log_line("aursavr: a monitor went away while opening its window; skipped");
            return Ok(None);
        }
    }
    // Not `with_fullscreen`: creating a full-screen window makes winit
    // inject a fake Alt press (to steal the foreground), which would
    // end the saver at once. Going full screen afterwards does not.
    window.set_fullscreen(Some(Fullscreen::Borderless(monitor)));
    window.set_visible(true);
    // Black at once: GPU setup can take a while, and an unpainted
    // window shows whatever was under it.
    paint_black(&window);
    window.set_cursor_visible(false);
    Ok(Some(window))
}

/// Whether a keyboard event ends the saver: a real key press does. Releases do
/// not, and neither do synthetic presses, which winit injects for keys that
/// were already held when a window gained focus.
fn key_exits(state: ElementState, is_synthetic: bool) -> bool {
    state == ElementState::Pressed && !is_synthetic
}

/// Why `event` should end the saver, or `None` if it should not. Mouse
/// movement is not handled here (see [`should_exit_on_mouse`]).
pub fn exit_reason(event: &WindowEvent) -> Option<&'static str> {
    match event {
        // Synthetic presses are keys already held when a window gains focus.
        WindowEvent::KeyboardInput { event, is_synthetic, .. }
            if key_exits(event.state, *is_synthetic) =>
        {
            Some("key")
        }
        WindowEvent::MouseInput { state: ElementState::Pressed, .. } => Some("mouse button"),
        WindowEvent::MouseWheel { .. } => Some("mouse wheel"),
        // winit takes touch input itself (WM_TOUCH / WM_POINTER), so a tap
        // never arrives as a click; any touch ends the saver like a click.
        WindowEvent::Touch(_) => Some("touch"),
        _ => None,
    }
}

/// Ends the event loop, noting why (diagnostics only).
fn quit(event_loop: &ActiveEventLoop, reason: &str) {
    eprintln!("aursavr: exit on {reason}");
    event_loop.exit();
}

/// The configuration `surface` will use on `window`, with an 8-bit format.
fn prepare(
    shared: &SharedGpu,
    surface: &wgpu::Surface<'static>,
    window: &Window,
) -> Result<wgpu::SurfaceConfiguration, Error> {
    let caps = surface.get_capabilities(&shared.adapter);
    let format = caps
        .formats
        .iter()
        .copied()
        .find(|f| is_supported_format(*f))
        .ok_or("no 8-bit surface format")?;
    let inner = window.inner_size();
    let mut config = surface
        .get_default_config(&shared.adapter, inner.width.max(1), inner.height.max(1))
        .ok_or("surface is not supported by the adapter")?;
    config.format = format;
    config.present_mode = wgpu::PresentMode::Fifo;
    Ok(config)
}

/// Stops rendering a screen after a GPU failure; it is painted black instead.
fn give_up(screen: &mut Screen) {
    log_line("aursavr: a screen's surface failed; showing black there");
    screen.gpu = None;
    screen.window.request_redraw();
}

/// Fills the window's client area with black using GDI. Used for blank
/// secondary monitors and whenever the GPU cannot be used; never called on a
/// window whose surface is configured.
fn paint_black(window: &Window) {
    let Ok(handle) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(h) = handle.as_raw() else {
        return;
    };
    let hwnd = HWND(h.hwnd.get() as *mut core::ffi::c_void);
    let mut rect = RECT::default();
    // SAFETY: `hwnd` is our live window; `rect` is a valid out pointer; the
    // DC is released right after use; the stock brush needs no cleanup.
    unsafe {
        if GetClientRect(hwnd, &mut rect).is_err() {
            return;
        }
        let hdc = GetDC(Some(hwnd));
        if hdc.is_invalid() {
            return;
        }
        FillRect(hdc, &rect, HBRUSH(GetStockObject(BLACK_BRUSH).0));
        ReleaseDC(Some(hwnd), hdc);
    }
}

impl ApplicationHandler<Built> for SaverApp {
    fn user_event(&mut self, _event_loop: &ActiveEventLoop, built: Built) {
        self.start_rendering(built);
    }

    fn new_events(&mut self, _event_loop: &ActiveEventLoop, cause: StartCause) {
        if let StartCause::ResumeTimeReached { .. } = cause {
            self.tick();
        }
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.screens.is_empty() {
            if let Err(e) = self.create_windows(event_loop) {
                self.error.get_or_insert(e);
                event_loop.exit();
            }
            // The mouse grace period starts when the windows are up.
            self.launch = Instant::now();
            self.last_tick = self.launch;
            self.next_frame = self.launch;
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if let Some(reason) = exit_reason(&event) {
            quit(event_loop, reason);
            return;
        }
        match event {
            // Only for our screens: a window dropped in `open_window` (its
            // monitor went away) still sends `Destroyed`, and must not quit.
            WindowEvent::CloseRequested | WindowEvent::Destroyed
                if self.screens.iter().any(|s| s.window.id() == id) =>
            {
                quit(event_loop, "close")
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.mouse_moved(event_loop, id, position.x, position.y)
            }
            WindowEvent::Resized(size) => self.resize(id, size),
            WindowEvent::RedrawRequested => self.draw(id),
            _ => {}
        }
    }

    /// The loop is ending: hide every window first, so a slow GPU teardown
    /// never leaves a black topmost window on screen.
    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        for screen in &self.screens {
            screen.window.set_visible(false);
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if !self.any_rendering() {
            // Nothing animates: sleep until input or a repaint request.
            event_loop.set_control_flow(ControlFlow::Wait);
            return;
        }
        let interval = frame_interval(self.profile.fps);
        let now = Instant::now();
        if self.next_frame <= now {
            self.next_frame += interval;
            if self.next_frame <= now {
                // Fell behind (e.g. the machine slept): don't try to catch up.
                self.next_frame = now + interval;
            }
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_frame));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::dpi::PhysicalPosition;
    use winit::event::{DeviceId, MouseButton, MouseScrollDelta, Touch, TouchPhase};

    #[test]
    fn only_a_real_key_press_exits() {
        use winit::event::ElementState::{Pressed, Released};
        assert!(key_exits(Pressed, false));
        // A release does not end the saver (the key may have been held on entry).
        assert!(!key_exits(Released, false));
        // Synthetic presses are keys already held when a window gains focus.
        assert!(!key_exits(Pressed, true));
        assert!(!key_exits(Released, true));
    }

    #[test]
    fn no_exit_during_grace_period_even_for_a_big_move() {
        assert!(!should_exit_on_mouse((0.0, 0.0), (100.0, 0.0), 0));
        assert!(!should_exit_on_mouse((0.0, 0.0), (100.0, 100.0), 499));
    }

    #[test]
    fn small_move_after_grace_does_not_exit() {
        assert!(!should_exit_on_mouse((0.0, 0.0), (5.0, 0.0), 1000));
        assert!(!should_exit_on_mouse((10.0, 10.0), (16.0, 18.0), 1000)); // exactly 10 px
    }

    #[test]
    fn big_move_after_grace_exits() {
        assert!(should_exit_on_mouse((0.0, 0.0), (50.0, 0.0), 1000));
        assert!(should_exit_on_mouse((0.0, 0.0), (8.0, 8.0), 500)); // 11.3 px, at 500 ms
    }

    #[test]
    fn non_finite_positions_do_not_exit() {
        assert!(!should_exit_on_mouse((0.0, 0.0), (f64::NAN, 0.0), 1000));
    }

    #[test]
    fn seeds_differ_per_monitor() {
        for launch in [0u32, 1, 0xdead_beef, u32::MAX] {
            let seeds: Vec<u32> = (0..16).map(|i| monitor_seed(launch, i)).collect();
            for (i, a) in seeds.iter().enumerate() {
                for b in &seeds[i + 1..] {
                    assert_ne!(a, b, "launch {launch}");
                }
            }
        }
    }

    #[test]
    fn seeds_change_with_launch() {
        assert_ne!(monitor_seed(1, 0), monitor_seed(2, 0));
    }

    fn touch(phase: TouchPhase) -> WindowEvent {
        WindowEvent::Touch(Touch {
            device_id: DeviceId::dummy(),
            phase,
            location: PhysicalPosition::new(10.0, 20.0),
            force: None,
            id: 1,
        })
    }

    #[test]
    fn any_touch_exits() {
        // winit turns touch into Touch events only, never into clicks.
        for phase in [TouchPhase::Started, TouchPhase::Moved, TouchPhase::Ended, TouchPhase::Cancelled]
        {
            assert_eq!(exit_reason(&touch(phase)), Some("touch"), "{phase:?}");
        }
    }

    #[test]
    fn mouse_press_and_wheel_exit_but_release_does_not() {
        let press = WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            state: ElementState::Pressed,
            button: MouseButton::Left,
        };
        let release = WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            state: ElementState::Released,
            button: MouseButton::Left,
        };
        let wheel = WindowEvent::MouseWheel {
            device_id: DeviceId::dummy(),
            delta: MouseScrollDelta::LineDelta(0.0, 1.0),
            phase: TouchPhase::Moved,
        };
        assert_eq!(exit_reason(&press), Some("mouse button"));
        assert_eq!(exit_reason(&release), None);
        assert_eq!(exit_reason(&wheel), Some("mouse wheel"));
        assert_eq!(exit_reason(&WindowEvent::RedrawRequested), None);
    }

    #[test]
    fn cpu_adapters_are_not_used() {
        assert!(!adapter_usable(wgpu::DeviceType::Cpu));
        for t in [
            wgpu::DeviceType::IntegratedGpu,
            wgpu::DeviceType::DiscreteGpu,
            wgpu::DeviceType::VirtualGpu,
            wgpu::DeviceType::Other,
        ] {
            assert!(adapter_usable(t), "{t:?}");
        }
    }

    #[test]
    fn monitor_usable_needs_a_rect_with_area() {
        assert!(monitor_usable(Some((0, 0, 1920, 1080))));
        assert!(monitor_usable(Some((-1920, -200, 0, 880))));
        assert!(!monitor_usable(None), "a failed GetMonitorInfoW");
        assert!(!monitor_usable(Some((0, 0, 0, 1080))));
        assert!(!monitor_usable(Some((0, 0, 1920, 0))));
        assert!(!monitor_usable(Some((100, 100, 50, 200))));
    }

    #[test]
    fn screen_targets_drops_unusable_monitors() {
        let list = vec![('a', Some((0, 0, 10, 10))), ('b', None), ('c', Some((10, 0, 20, 10)))];
        assert_eq!(screen_targets(list), vec![Some('a'), Some('c')]);
    }

    #[test]
    fn screen_targets_falls_back_to_one_covering_window() {
        let none: Vec<(char, Option<MonitorRect>)> = Vec::new();
        assert_eq!(screen_targets(none), vec![None]);
        let all_bad = vec![('a', None), ('b', Some((0, 0, 0, 0)))];
        assert_eq!(screen_targets(all_bad), vec![None]);
    }

    #[test]
    fn building_does_not_hold_up_the_caller() {
        use std::sync::mpsc;
        let (release, gate) = mpsc::channel::<()>();
        let (deliver, delivered) = mpsc::channel();
        let build = in_background(
            // True only if released while waiting, not by giving up.
            move || gate.recv_timeout(Duration::from_secs(2)).is_ok(),
            move |released| deliver.send(released).unwrap(),
        )
        .unwrap();
        assert!(delivered.try_recv().is_err(), "the work finished before the call returned");
        release.send(()).unwrap();
        assert_eq!(delivered.recv_timeout(Duration::from_secs(5)), Ok(true));
        build.join().unwrap();
    }

    #[test]
    fn frame_interval_is_reexported() {
        let us = frame_interval(30).as_micros();
        assert!((33_300..=33_400).contains(&us));
        let _ = frame_interval(0);
    }
}
