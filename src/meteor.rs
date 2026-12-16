//! Shooting stars: at most one on a screen at a time, scheduled like the
//! islands as a pure function of time and seed, so there is no state.

use crate::camera::stretch_unit;

/// Time is cut into slots of this many seconds, each with at most one star.
const SLOT: f64 = 10.0;

/// One shooting star as it is at this moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Meteor {
    /// Where it appeared: x as a fraction of the screen's width from the
    /// centre (-0.5..0.5), y in screen heights up from the bottom.
    pub start: [f32; 2],
    /// Its heading, a unit vector (x right, y up).
    pub dir: [f32; 2],
    /// How far its head has gone from `start`, in screen heights.
    pub travel: f32,
    /// The length of the trail behind the head, in screen heights.
    pub tail: f32,
    /// Its brightness, 0..1.
    pub glow: f32,
}

/// The shooting star in flight at wall-clock time `t` seconds, if any, with
/// `per_minute` of them on average.
pub fn meteor(t: f32, per_minute: f32, seed: u32) -> Option<Meteor> {
    if !(per_minute > 0.0 && t.is_finite()) {
        return None;
    }
    let t = f64::from(t).max(0.0);
    let slot = (t / SLOT).floor();
    // Its own hashes, apart from the foreground's, which use the same seed.
    let unit = |salt: u32| stretch_unit(seed, slot as u32, 0x6d2b_79f5 ^ salt);
    if unit(1) >= (f64::from(per_minute) * SLOT / 60.0).min(1.0) {
        return None;
    }
    let life = 1.4 + 0.8 * unit(2);
    let age = t - slot * SLOT - unit(3) * (SLOT - life);
    if !(0.0..life).contains(&age) {
        return None;
    }
    let progress = age / life;
    let fall = (20.0 + 40.0 * unit(4)).to_radians();
    let side = if unit(5) < 0.5 { -1.0 } else { 1.0 };
    let travel = (0.25 + 0.15 * unit(6)) * progress;
    // Most are faint; now and then a bright one.
    let brightness = 0.35 + 0.65 * unit(7).powi(3);
    Some(Meteor {
        start: [(0.9 * unit(8) - 0.45) as f32, (0.6 + 0.35 * unit(9)) as f32],
        dir: [(side * fall.cos()) as f32, (-fall.sin()) as f32],
        travel: travel as f32,
        tail: travel.min(0.1 + 0.08 * unit(10)) as f32,
        glow: (brightness * (std::f64::consts::PI * progress).sin()) as f32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Flights starting within an hour, sampled finely enough to see each.
    fn flights(per_minute: f32, seed: u32) -> usize {
        let mut n = 0;
        let mut flying = false;
        for i in 0..36_000 {
            let now = meteor(i as f32 * 0.1, per_minute, seed).is_some();
            n += usize::from(now && !flying);
            flying = now;
        }
        n
    }

    #[test]
    fn meteors_follow_the_rate() {
        let (quiet, shower) = (flights(0.4, 7), flights(3.0, 7));
        assert!((12..=40).contains(&quiet), "{quiet} in an hour at 0.4 a minute");
        assert!((130..=230).contains(&shower), "{shower} in an hour at 3 a minute");
    }

    #[test]
    fn a_flight_is_long_enough_to_follow() {
        let (mut lengths, mut run) = (Vec::new(), 0u32);
        for i in 0..360_000 {
            if meteor(i as f32 * 0.01, 3.0, 7).is_some() {
                run += 1;
            } else if run > 0 {
                lengths.push(f64::from(run) * 0.01);
                run = 0;
            }
        }
        assert!(lengths.len() > 100);
        for l in lengths {
            assert!((1.35..=2.25).contains(&l), "a flight of {l} s");
        }
    }

    #[test]
    fn no_meteor_at_rate_zero() {
        for rate in [0.0, -1.0, f32::NAN] {
            assert_eq!(flights(rate, 7), 0, "rate {rate}");
        }
    }

    #[test]
    fn meteor_stays_in_the_sky() {
        let mut seen = 0;
        for i in 0..36_000 {
            let Some(m) = meteor(i as f32 * 0.1, 3.0, 11) else { continue };
            seen += 1;
            assert!(m.start[0].abs() <= 0.5);
            assert!((0.6..=0.95).contains(&m.start[1]));
            assert!(((m.dir[0] * m.dir[0] + m.dir[1] * m.dir[1]) - 1.0).abs() < 1e-4);
            assert!(m.dir[1] < 0.0, "it must fall");
            assert!((0.0..=0.4).contains(&m.travel));
            assert!(m.tail >= 0.0 && m.tail <= m.travel + 1e-6);
            assert!((0.0..=1.0).contains(&m.glow));
            // Even its head at the end is above the tallest land.
            assert!(m.start[1] + m.dir[1] * m.travel > 0.2);
        }
        assert!(seen > 100);
    }

    #[test]
    fn meteor_is_safe_for_any_time() {
        for t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -5.0, 1e30, f32::MAX] {
            if let Some(m) = meteor(t, 6.0, 3) {
                assert!([m.travel, m.tail, m.glow, m.start[0]].iter().all(|v| v.is_finite()));
            }
        }
    }
}
