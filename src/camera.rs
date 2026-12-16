//! Slow camera drift for the aurora sky.

/// Peak drift per axis, in screen heights.
const AMPLITUDE: f64 = 0.05;
/// Base angular frequencies (rad/s) at speed 1.0. Two unrelated values give a
/// Lissajous path that does not retrace itself. Even at speed 3.0 the offset
/// changes by under 0.0001 per 10 ms, far below visible steps.
const FREQ_X: f64 = 0.0173;
const FREQ_Y: f64 = 0.0111;

/// Cheap integer mix (murmur3 finaliser) so nearby seeds get unrelated phases.
fn mix(mut h: u32) -> u32 {
    h ^= h >> 16;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^ (h >> 16)
}

/// Phase in 0..2*pi derived from `seed` and an axis `salt`.
fn phase(seed: u32, salt: u32) -> f64 {
    f64::from(mix(seed ^ salt)) / f64::from(u32::MAX) * std::f64::consts::TAU
}

/// Camera pan offset in screen heights at wall-clock time `t` seconds.
///
/// A slow Lissajous drift, each component within +/-0.05. `speed` scales time
/// (0 freezes the camera at `[0, 0]`); `seed` sets the phases so each screen
/// drifts differently. Non-finite or negative `speed`, and non-finite `t`,
/// are treated as 0. The phase is computed in f64 so it stays smooth after
/// days of uptime.
pub fn camera_offset(t: f32, speed: f32, seed: u32) -> [f32; 2] {
    if !(speed.is_finite() && speed > 0.0) {
        return [0.0, 0.0];
    }
    let t = if t.is_finite() { f64::from(t) } else { 0.0 };
    let ts = t * f64::from(speed);
    let x = AMPLITUDE * (FREQ_X * ts + phase(seed, 0x9e37_79b9)).sin();
    let y = AMPLITUDE * (FREQ_Y * ts + phase(seed, 0x7f4a_7c15)).sin();
    [x as f32, y as f32]
}

/// How far the viewpoint has travelled along the landscape at wall-clock
/// time `t` seconds, in screen heights of the nearest ground.
///
/// The shader shifts each layer of land by a fraction of this (the nearest
/// by all of it), so the layers slide past each other as on a slow walk. It
/// is a wander, not a march: two slow sines of unrelated periods (about 34
/// and 13 minutes at speed 1), so it never repeats exactly, never jumps, and
/// stays within +/-[`PAN_REACH`], which keeps the land's noise coordinates
/// small. At speed 1 the nearest ground moves at most about 0.011 screen
/// heights a second. `speed` and `seed` are as for [`camera_offset`], and
/// the same inputs are treated as 0.
pub fn pan_offset(t: f32, speed: f32, seed: u32) -> f32 {
    if !(speed.is_finite() && speed > 0.0) {
        return 0.0;
    }
    let t = if t.is_finite() { f64::from(t) } else { 0.0 };
    let ts = t * f64::from(speed);
    let slow = PAN_SLOW * (PAN_FREQ_SLOW * ts + phase(seed, 0x2545_f491)).sin();
    let quick = PAN_QUICK * (PAN_FREQ_QUICK * ts + phase(seed, 0x6c07_8965)).sin();
    (slow + quick) as f32
}

/// Sizes (screen heights) and angular frequencies (rad/s at speed 1.0) of
/// the pan's two sines.
const PAN_SLOW: f64 = 2.0;
const PAN_QUICK: f64 = 0.6;
const PAN_FREQ_SLOW: f64 = 0.0031;
const PAN_FREQ_QUICK: f64 = 0.0083;
/// The pan never goes further than this from where it started.
pub const PAN_REACH: f32 = (PAN_SLOW + PAN_QUICK) as f32;

/// The near land's place in time: it holds still on one stretch of ground
/// (`from`, an offset in screen heights added to the land's coordinate) and
/// now and then cross-fades to the next (`to`), `fade` going from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stretch {
    pub from: f32,
    pub to: f32,
    pub fade: f32,
}

/// Seconds (at speed 1) from the start of one stretch's period to the next's.
const STRETCH_PERIOD: f64 = 330.0;
/// How long a fade lasts, and the window (from the period's start) in which
/// it may begin. It always ends before the period does, so a hold comes out
/// between about 225 and 385 seconds.
const STRETCH_FADE: f64 = 25.0;
const STRETCH_FADE_EARLIEST: f64 = 225.0;
const STRETCH_FADE_SPREAD: f64 = 80.0;
/// Stretch `n >= 1` sits `STRETCH_NEAR_MIN` to `STRETCH_NEAR_MIN +
/// STRETCH_NEAR_SPREAD` screen heights from the start, on alternate sides, so
/// neighbouring stretches are always at least two 16:9 screen widths apart.
const STRETCH_NEAR_MIN: f64 = 4.0;
const STRETCH_NEAR_SPREAD: f64 = 8.0;

/// A hash of `seed`, the stretch number `n` and a `salt`, in 0..1.
pub(crate) fn stretch_unit(seed: u32, n: u32, salt: u32) -> f64 {
    f64::from(mix(mix(seed ^ salt).wrapping_add(n))) / 4_294_967_296.0
}

/// Where stretch `n` of the land lies. Stretch 0 is the land as it starts.
fn stretch_offset(seed: u32, n: u32) -> f32 {
    if n == 0 {
        return 0.0;
    }
    let sign = if n % 2 == 1 { 1.0 } else { -1.0 };
    (sign * (STRETCH_NEAR_MIN + STRETCH_NEAR_SPREAD * stretch_unit(seed, n, 0x1b87_3593))) as f32
}

/// The near land's stretch and fade at wall-clock time `t` seconds.
///
/// The nearest ground does not scroll (a slow slide makes its thin treetops
/// shimmer): it holds still for about four to six minutes, then fades over
/// about 25 seconds to a different stretch of ground. It is a pure function
/// of time, like [`pan_offset`], so it needs no state: time is cut into fixed
/// periods, and in each the fade starts at a point hashed from `seed` and the
/// period's number. `speed` scales time (and so the hold and the fade);
/// non-finite or non-positive `speed` gives a still `[0, 0]` stretch with no
/// fade, and a non-finite `t` is treated as 0 (the start). A fade that has
/// arrived is reported as a hold on the new stretch
/// (`from == to`, `fade == 0`), never as `fade == 1`. The first stretch is
/// offset 0, the land exactly as it was before the pan.
pub fn foreground_stretch(t: f32, speed: f32, seed: u32) -> Stretch {
    if !(speed.is_finite() && speed > 0.0) {
        return Stretch { from: 0.0, to: 0.0, fade: 0.0 };
    }
    let t = if t.is_finite() { f64::from(t).max(0.0) } else { 0.0 };
    let ts = t * f64::from(speed);
    let period = (ts / STRETCH_PERIOD).floor();
    let into = ts - period * STRETCH_PERIOD;
    let n = period as u32;
    let start = STRETCH_FADE_EARLIEST + STRETCH_FADE_SPREAD * stretch_unit(seed, n, 0x2c1b_3c6d);
    let x = ((into - start) / STRETCH_FADE).clamp(0.0, 1.0);
    let (from, to) = (stretch_offset(seed, n), stretch_offset(seed, n.wrapping_add(1)));
    if x >= 1.0 {
        // The fade has arrived: a plain hold on the new ground (the same as
        // the next period's start), so the shader's slower fading path runs
        // only while the picture is actually changing.
        return Stretch { from: to, to, fade: 0.0 };
    }
    Stretch { from, to, fade: (x * x * (3.0 - 2.0 * x)) as f32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pan_is_bounded_finite_and_zero_when_still() {
        for speed in [0.3, 1.0, 3.0] {
            for i in 0..20_000 {
                let v = pan_offset(i as f32 * 4.3, speed, 7);
                assert!(v.is_finite() && v.abs() <= PAN_REACH + 1e-4, "{v}");
            }
        }
        assert_eq!(pan_offset(123.0, 0.0, 5), 0.0);
        assert_eq!(pan_offset(123.0, f32::NAN, 5), 0.0);
        assert_eq!(pan_offset(123.0, -1.0, 5), 0.0);
        let bad = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e30, f32::MAX];
        for &t in &bad {
            for &s in &bad {
                let v = pan_offset(t, s, 42);
                assert!(v.is_finite() && v.abs() <= PAN_REACH + 1e-4, "t={t} s={s}");
            }
        }
    }

    #[test]
    fn pan_travels_far_slowly_and_without_steps() {
        let all: Vec<f32> = (0..20_000).map(|i| pan_offset(i as f32 * 0.5, 1.0, 7)).collect();
        let (lo, hi) = all.iter().fold((f32::MAX, f32::MIN), |(l, h), &v| (l.min(v), h.max(v)));
        // It covers several screen heights of ground over a few hours...
        assert!(hi - lo > 3.0, "range {}", hi - lo);
        // ...and a frame (1/30 s) moves the nearest ground by well under a
        // pixel of a 1080-line screen, even at the fastest setting.
        for speed in [1.0, 3.0] {
            for i in 0..20_000 {
                let t = i as f32 * 0.37;
                let step = (pan_offset(t + 1.0 / 30.0, speed, 3) - pan_offset(t, speed, 3)).abs();
                assert!(step < speed * 0.012 / 30.0 + 2e-5, "step {step} at {t}");
            }
        }
    }

    #[test]
    fn pan_is_deterministic_and_differs_by_seed() {
        assert_eq!(pan_offset(55.5, 1.5, 9), pan_offset(55.5, 1.5, 9));
        assert_ne!(pan_offset(100.0, 1.0, 1), pan_offset(100.0, 1.0, 2));
        assert_ne!(pan_offset(0.0, 1.0, 1), pan_offset(0.0, 1.0, 2));
    }

    fn samples(speed: f32, seed: u32) -> impl Iterator<Item = [f32; 2]> {
        (0..10_000).map(move |i| camera_offset(i as f32 * 0.36, speed, seed))
    }

    #[test]
    fn bounded_at_speed_one_and_three() {
        for speed in [1.0, 3.0] {
            for [x, y] in samples(speed, 7) {
                assert!(x.abs() <= 0.06 && y.abs() <= 0.06, "{x} {y}");
            }
        }
    }

    #[test]
    fn actually_moves() {
        let xs: Vec<f32> = samples(1.0, 7).map(|p| p[0]).collect();
        let (lo, hi) = xs.iter().fold((f32::MAX, f32::MIN), |(l, h), &v| (l.min(v), h.max(v)));
        assert!(hi - lo > 0.05, "range {}", hi - lo);
    }

    #[test]
    fn continuous_even_at_max_speed() {
        for speed in [1.0, 3.0] {
            for i in 0..10_000 {
                let t = i as f32 * 0.36;
                let a = camera_offset(t, speed, 3);
                let b = camera_offset(t + 0.01, speed, 3);
                assert!((a[0] - b[0]).abs() < 0.001 && (a[1] - b[1]).abs() < 0.001);
            }
        }
    }

    #[test]
    fn continuity_is_tight_at_speed_three() {
        for i in 0..10_000 {
            let t = i as f32 * 0.36;
            let a = camera_offset(t, 3.0, 3);
            let b = camera_offset(t + 0.01, 3.0, 3);
            assert!((a[0] - b[0]).abs() < 1e-4 && (a[1] - b[1]).abs() < 1e-4);
        }
    }

    #[test]
    fn zero_at_speed_zero() {
        assert_eq!(camera_offset(123.0, 0.0, 5), [0.0, 0.0]);
    }

    #[test]
    fn seeds_differ() {
        let a = camera_offset(100.0, 1.0, 1);
        let b = camera_offset(100.0, 1.0, 2);
        assert_ne!(a, b);
        // Differ at the start too, not just at one instant.
        assert_ne!(camera_offset(0.0, 1.0, 1), camera_offset(0.0, 1.0, 2));
    }

    #[test]
    fn deterministic() {
        assert_eq!(camera_offset(55.5, 1.5, 9), camera_offset(55.5, 1.5, 9));
    }

    #[test]
    fn never_nan_or_inf() {
        let bad = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e30, -1e30, f32::MAX, 0.0];
        for &t in &bad {
            for &s in &bad {
                let [x, y] = camera_offset(t, s, 42);
                assert!(x.is_finite() && y.is_finite(), "t={t} s={s}");
                assert!(x.abs() <= 0.06 && y.abs() <= 0.06);
            }
        }
        assert_eq!(camera_offset(10.0, f32::NAN, 1), [0.0, 0.0]);
    }

    fn first_fade_time(speed: f32, seed: u32) -> f32 {
        (0..40_000)
            .map(|i| i as f32 * 0.1)
            .find(|&t| foreground_stretch(t, speed, seed).fade > 0.0)
            .expect("a fade begins within 4000 s")
    }

    #[test]
    fn stretch_is_still_for_bad_speed_or_time() {
        let still = Stretch { from: 0.0, to: 0.0, fade: 0.0 };
        for speed in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert_eq!(foreground_stretch(500.0, speed, 3), still, "speed {speed}");
        }
        for t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -50.0] {
            let s = foreground_stretch(t, 1.0, 3);
            let ok = s.from.is_finite() && s.to.is_finite() && (0.0..=1.0).contains(&s.fade);
            assert!(ok, "t={t} {s:?}");
        }
    }

    #[test]
    fn stretch_starts_on_offset_zero_and_holds_first() {
        for seed in 1..50 {
            for t in [0.0, 200.0] {
                let s = foreground_stretch(t, 1.0, seed);
                assert_eq!((s.from, s.fade), (0.0, 0.0), "seed {seed} t {t}");
            }
        }
    }

    #[test]
    fn stretch_is_bounded_for_a_long_uptime() {
        for speed in [0.3, 1.0, 3.0] {
            for i in 0..10_000 {
                let s = foreground_stretch(i as f32 * 997.0, speed, 11);
                assert!(s.from.is_finite() && s.to.is_finite(), "{s:?}");
                assert!(s.from.abs() <= 12.0 && s.to.abs() <= 12.0, "{s:?}");
                assert!((0.0..=1.0).contains(&s.fade), "{s:?}");
            }
        }
    }

    #[test]
    fn stretch_holds_for_minutes_then_fades_for_about_25_seconds() {
        // Steady = still at one end (fade 0 or 1); moving = part way.
        let step = 0.5;
        let (mut steady, mut moving) = (0.0f32, 0.0f32);
        let (mut steady_runs, mut moving_runs) = (Vec::new(), Vec::new());
        for i in 0..43_200 {
            let f = foreground_stretch(i as f32 * step, 1.0, 7).fade;
            if f > 0.0 && f < 1.0 {
                if steady > 0.0 {
                    steady_runs.push(steady);
                    steady = 0.0;
                }
                moving += step;
            } else {
                if moving > 0.0 {
                    moving_runs.push(moving);
                    moving = 0.0;
                }
                steady += step;
            }
        }
        assert!(moving_runs.len() >= 50, "{} fades in 6 hours", moving_runs.len());
        // The last steady run is cut short by the end of the sample.
        for r in &steady_runs {
            assert!(*r >= 200.0, "a hold of only {r} s");
        }
        for r in &moving_runs {
            assert!((10.0..=30.0).contains(r), "a fade of {r} s");
        }
    }

    #[test]
    fn stretches_join_without_a_jump() {
        let mut prev = foreground_stretch(0.0, 1.0, 7);
        let mut joins = 0;
        for i in 1..43_200 {
            let s = foreground_stretch(i as f32 * 0.5, 1.0, 7);
            assert!(s.from == s.to || (s.to - s.from).abs() >= 3.6, "{s:?}");
            if prev.fade > 0.5 && s.fade == 0.0 {
                joins += 1;
                assert!(prev.fade > 0.99, "{prev:?} -> {s:?}");
                assert!((s.from - prev.to).abs() < 1e-6, "{prev:?} -> {s:?}");
            }
            prev = s;
        }
        assert!(joins >= 50, "{joins} joins in 6 hours");
    }

    #[test]
    fn a_finished_fade_is_a_plain_hold_not_a_full_fade() {
        // The shader's slow path runs while fade > 0, so a fade that has
        // arrived must read as a hold on the new ground, and never sit at 1.
        for seed in 1..20 {
            let done = foreground_stretch(329.999, 1.0, seed);
            let next = foreground_stretch(330.5, 1.0, seed);
            assert_eq!((done.fade, done.from == done.to), (0.0, true), "seed {seed}: {done:?}");
            assert_eq!(done.from, next.from, "seed {seed}: the hold moved at the period's edge");
        }
        for i in 0..43_200 {
            let s = foreground_stretch(i as f32 * 0.5, 1.0, 7);
            assert!(s.fade < 1.0, "{s:?} at {} s", i as f32 * 0.5);
        }
    }

    #[test]
    fn stretch_is_deterministic_differs_by_seed_and_scales_with_speed() {
        assert_eq!(foreground_stretch(400.0, 1.5, 9), foreground_stretch(400.0, 1.5, 9));
        assert_ne!(foreground_stretch(400.0, 1.0, 1).to, foreground_stretch(400.0, 1.0, 2).to);
        assert_ne!(first_fade_time(1.0, 1), first_fade_time(1.0, 2));
        let (slow, fast) = (first_fade_time(1.0, 7), first_fade_time(3.0, 7));
        assert!((fast * 3.0 - slow).abs() < 0.1 * slow, "{slow} s at speed 1, {fast} s at 3");
    }
}
