//! Per-frame helpers shared by the full-screen runner, the `/p` preview and
//! the settings window: frame pacing, the animation clock and the surface
//! formats the renderer can draw into.

use std::time::Duration;

/// The longest step the animation clock takes in one frame. A longer gap
/// (sleep, a stalled machine, a debugger) advances the scene by this much
/// only, so it never jumps.
pub const MAX_FRAME_STEP: f64 = 0.1;

/// Seconds after which [`scene_time`] wraps; matches the wrap in
/// `scene_params`, so the scene jumps once a day at most.
const CLOCK_WRAP: f64 = 86_400.0;

/// Time between frames at `fps`; 0 is treated as 1 fps.
pub fn frame_interval(fps: u32) -> Duration {
    Duration::from_secs(1) / fps.max(1)
}

/// Advances the monotonic animation clock (seconds, f64) by a wall-clock
/// step, clamped to [`MAX_FRAME_STEP`].
pub fn advance_clock(t: f64, dt: Duration) -> f64 {
    t + dt.as_secs_f64().min(MAX_FRAME_STEP)
}

/// Narrows the f64 clock to the f32 that `scene_params` takes, wrapping at a
/// day first so the precision never gets coarser than at the end of a day,
/// however long we run: about 4 ms below 65,536 s and 7.8 ms above it.
pub fn scene_time(t: f64) -> f32 {
    if !t.is_finite() {
        return 0.0;
    }
    let w = t.rem_euclid(CLOCK_WRAP) as f32;
    if w < CLOCK_WRAP as f32 {
        w
    } else {
        0.0
    }
}

/// Whether the renderer can draw into a target of this format. The blit
/// writes gamma-encoded 8-bit values, so only 8-bit UNORM or UNORM-sRGB
/// formats give correct colour (see `Renderer::new`).
pub fn is_supported_format(format: wgpu::TextureFormat) -> bool {
    matches!(
        format,
        wgpu::TextureFormat::Bgra8Unorm
            | wgpu::TextureFormat::Rgba8Unorm
            | wgpu::TextureFormat::Bgra8UnormSrgb
            | wgpu::TextureFormat::Rgba8UnormSrgb
    )
}


/// Consecutive frames a surface may fail (outdated, lost, validation)
/// before a screen gives up on the GPU.
pub const MAX_SURFACE_FAILURES: u32 = 3;

/// What `get_current_texture` reported, without the texture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceState {
    /// `Success`.
    Ready,
    /// `Suboptimal`: a usable frame that no longer matches the surface.
    Suboptimal,
    /// `Timeout` or `Occluded`: try again next frame.
    Busy,
    /// `Outdated`: must be reconfigured before use.
    Outdated,
    /// `Lost` or `Validation`: must be recreated.
    Lost,
}

/// What to do with the surface this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceAction {
    Present,
    PresentThenReconfigure,
    Skip,
    Reconfigure,
    Recreate,
    GiveUp,
}

/// Decides how to handle a surface. `size_changed` says whether the window
/// size differs from the configured size; `failures` is the number of
/// consecutive failed frames before this one. A Suboptimal frame only costs a
/// swapchain rebuild when the size really changed (some drivers report
/// Suboptimal on every frame), and a surface stuck Outdated or Lost gives up
/// after [`MAX_SURFACE_FAILURES`] frames instead of rebuilding forever.
pub fn surface_action(state: SurfaceState, size_changed: bool, failures: u32) -> SurfaceAction {
    let exhausted = failures.saturating_add(1) >= MAX_SURFACE_FAILURES;
    match state {
        SurfaceState::Ready => SurfaceAction::Present,
        SurfaceState::Suboptimal if size_changed => SurfaceAction::PresentThenReconfigure,
        SurfaceState::Suboptimal => SurfaceAction::Present,
        SurfaceState::Busy => SurfaceAction::Skip,
        SurfaceState::Outdated | SurfaceState::Lost if exhausted => SurfaceAction::GiveUp,
        SurfaceState::Outdated => SurfaceAction::Reconfigure,
        SurfaceState::Lost => SurfaceAction::Recreate,
    }
}

/// Screen area (pixels) that `resolution_scale` is defined against: 1080p.
pub const BUDGET_REFERENCE_PIXELS: f64 = 1920.0 * 1080.0;

/// The budget never takes the scale below this: the lowest
/// `resolution_scale` the config allows, so no screen gets blockier than
/// that setting already looks.
const BUDGET_MIN_SCALE: f32 = 0.25;

/// The render scale to use for a screen of `size` pixels, given the
/// configured `scale`. On screens up to 1080p in area this is `scale`
/// itself. A bigger screen gets the offscreen pixel count a 1080p screen
/// would get at `scale`, so GPU cost no longer grows with monitor size;
/// the aurora is soft and upscaled linearly, so this costs little visually.
/// The budget stops at 0.25 (the lowest setting), and a `scale` already
/// below that is kept. A non-finite `scale` counts as 1.0; the result is
/// in (0, 1].
pub fn budgeted_scale(scale: f32, size: (u32, u32)) -> f32 {
    let scale = if scale.is_finite() { scale.clamp(0.05, 1.0) } else { 1.0 };
    let area = f64::from(size.0) * f64::from(size.1);
    if area <= BUDGET_REFERENCE_PIXELS {
        return scale;
    }
    let factor = (BUDGET_REFERENCE_PIXELS / area).sqrt() as f32;
    (scale * factor).max(scale.min(BUDGET_MIN_SCALE))
}

/// A window's inner size as a surface size: at least 1x1.
pub fn surface_size(width: u32, height: u32) -> (u32, u32) {
    (width.max(1), height.max(1))
}

/// Configures a surface and reports whether that worked. A surface that was
/// never configured successfully must not be drawn to: wgpu panics on
/// `get_current_texture` for it, whatever error handler is installed.
pub fn try_configure(
    device: &wgpu::Device,
    surface: &wgpu::Surface<'_>,
    config: &wgpu::SurfaceConfiguration,
) -> Result<(), wgpu::Error> {
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    surface.configure(device, config);
    match pollster::block_on(scope.pop()) {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fifteen_fps_is_about_67ms() {
        assert_eq!(frame_interval(15).as_millis(), 66);
    }

    #[test]
    fn thirty_fps_is_about_33ms() {
        let us = frame_interval(30).as_micros();
        assert!((33_300..=33_400).contains(&us), "{us}");
    }

    #[test]
    fn zero_fps_does_not_divide_by_zero() {
        assert_eq!(frame_interval(0), Duration::from_secs(1));
    }

    #[test]
    fn clock_adds_small_steps() {
        assert!((advance_clock(10.0, Duration::from_millis(33)) - 10.033).abs() < 1e-9);
    }

    #[test]
    fn clock_clamps_a_long_pause() {
        // After sleep or a stall the scene moves on by one short step, not hours.
        let t = advance_clock(10.0, Duration::from_secs(3600));
        assert!((t - (10.0 + MAX_FRAME_STEP)).abs() < 1e-9, "{t}");
    }

    #[test]
    fn clock_keeps_precision_after_a_long_run() {
        // A week of 30 fps frames: f64 still resolves a 33 ms step.
        let t = 7.0 * 86_400.0;
        let next = advance_clock(t, Duration::from_millis(33));
        assert!((next - t - 0.033).abs() < 1e-6);
    }

    #[test]
    fn scene_time_wraps_at_a_day_in_f64() {
        let t = scene_time(7.0 * 86_400.0 + 12.5);
        assert!((t - 12.5).abs() < 1e-4, "{t}");
        assert!((0.0..86_400.0).contains(&scene_time(f64::NAN)));
        assert!((0.0..86_400.0).contains(&scene_time(-1e-30)));
    }

    #[test]
    fn eight_bit_formats_are_supported() {
        use wgpu::TextureFormat as F;
        for f in [F::Bgra8Unorm, F::Rgba8Unorm, F::Bgra8UnormSrgb, F::Rgba8UnormSrgb] {
            assert!(is_supported_format(f), "{f:?}");
        }
        for f in [F::Rgba16Float, F::Rgb10a2Unorm, F::Rgba8Snorm] {
            assert!(!is_supported_format(f), "{f:?}");
        }
    }
    #[test]
    fn ready_presents_and_busy_skips() {
        assert_eq!(surface_action(SurfaceState::Ready, true, 0), SurfaceAction::Present);
        assert_eq!(surface_action(SurfaceState::Busy, true, 2), SurfaceAction::Skip);
    }

    #[test]
    fn suboptimal_reconfigures_only_when_the_size_changed() {
        assert_eq!(surface_action(SurfaceState::Suboptimal, false, 0), SurfaceAction::Present);
        assert_eq!(
            surface_action(SurfaceState::Suboptimal, true, 0),
            SurfaceAction::PresentThenReconfigure
        );
    }

    #[test]
    fn outdated_reconfigures_then_gives_up() {
        assert_eq!(surface_action(SurfaceState::Outdated, false, 0), SurfaceAction::Reconfigure);
        assert_eq!(
            surface_action(SurfaceState::Outdated, true, MAX_SURFACE_FAILURES - 2),
            SurfaceAction::Reconfigure
        );
        assert_eq!(
            surface_action(SurfaceState::Outdated, true, MAX_SURFACE_FAILURES - 1),
            SurfaceAction::GiveUp
        );
    }

    #[test]
    fn lost_recreates_then_gives_up() {
        assert_eq!(surface_action(SurfaceState::Lost, false, 0), SurfaceAction::Recreate);
        assert_eq!(
            surface_action(SurfaceState::Lost, false, MAX_SURFACE_FAILURES - 1),
            SurfaceAction::GiveUp
        );
    }

    #[test]
    fn a_stuck_outdated_surface_stops_within_the_cap() {
        // Simulate a surface that reports Outdated forever.
        let mut failures = 0;
        let mut reconfigures = 0;
        loop {
            match surface_action(SurfaceState::Outdated, false, failures) {
                SurfaceAction::Reconfigure => {
                    reconfigures += 1;
                    failures += 1;
                }
                SurfaceAction::GiveUp => break,
                other => panic!("unexpected {other:?}"),
            }
            assert!(reconfigures <= MAX_SURFACE_FAILURES);
        }
        assert_eq!(reconfigures, MAX_SURFACE_FAILURES - 1);
    }

    /// Offscreen pixels for a screen of `size` at the budgeted scale.
    fn budgeted_pixels(scale: f32, size: (u32, u32)) -> f64 {
        let s = f64::from(budgeted_scale(scale, size));
        (f64::from(size.0) * s).round() * (f64::from(size.1) * s).round()
    }

    #[test]
    fn budget_leaves_1080p_and_smaller_screens_alone() {
        assert_eq!(budgeted_scale(0.5, (1920, 1080)), 0.5);
        assert_eq!(budgeted_scale(0.35, (1920, 1080)), 0.35);
        assert_eq!(budgeted_scale(0.5, (1280, 720)), 0.5);
        assert_eq!(budgeted_scale(1.0, (152, 112)), 1.0);
    }

    #[test]
    fn budget_gives_a_big_screen_the_pixels_of_1080p() {
        // 3440x1440 at 0.5 renders about as many pixels as 1080p at 0.5.
        let px = budgeted_pixels(0.5, (3440, 1440));
        let want = 960.0 * 540.0;
        assert!((px - want).abs() / want < 0.01, "{px}");
        // 4K at 1.0 renders a 1080p frame.
        assert!((budgeted_scale(1.0, (3840, 2160)) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn budget_keeps_the_scale_setting_meaningful_on_big_screens() {
        let size = (3440, 1440);
        let low = budgeted_pixels(0.25, size);
        let battery = budgeted_pixels(0.35, size);
        let mains = budgeted_pixels(0.5, size);
        let high = budgeted_pixels(0.75, size);
        let full = budgeted_pixels(1.0, size);
        assert!(low <= battery && battery < mains && mains < high && high < full);
    }

    #[test]
    fn budget_never_goes_below_the_lowest_setting() {
        // Battery (0.35) on 3440x1440 would budget to about 0.226; it stops at
        // 0.25, the lowest scale the settings allow, so it is never blockier
        // than that setting on any screen.
        assert_eq!(budgeted_scale(0.35, (3440, 1440)), 0.25);
        assert_eq!(budgeted_scale(0.25, (3840, 2160)), 0.25);
        // A setting below the floor is left as it is, not raised.
        assert_eq!(budgeted_scale(0.2, (3440, 1440)), 0.2);
    }

    #[test]
    fn budget_survives_odd_input() {
        for s in [budgeted_scale(f32::NAN, (3440, 1440)), budgeted_scale(0.5, (0, 0))] {
            assert!(s.is_finite() && s > 0.0 && s <= 1.0, "{s}");
        }
    }

    #[test]
    fn surface_size_is_at_least_one() {
        assert_eq!(surface_size(0, 0), (1, 1));
        assert_eq!(surface_size(3440, 1440), (3440, 1440));
    }
}
