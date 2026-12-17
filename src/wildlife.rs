//! Wildlife: animals that pass now and then. For now, geese. Like the
//! shooting stars they are scheduled as a pure function of time and seed, so
//! there is no state.

use crate::camera::stretch_unit;

/// Time is cut into slots of this many seconds, each with at most one flock.
const SLOT: f64 = 300.0;

/// A flock of geese crossing the sky, as it is at this moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flock {
    /// How high it flies, in screen heights up from the bottom.
    pub y: f32,
    /// Which way it goes: 1 to the right, -1 to the left.
    pub dir: f32,
    /// How far across the sky it is, 0 (just coming in) to 1 (just gone).
    pub progress: f32,
    /// One goose's wingspan, in screen heights.
    pub size: f32,
    /// How many geese, in a V.
    pub count: u32,
    /// Where the wings are in their beat, 0..1.
    pub beat: f32,
}

/// The most geese in a flock.
pub const MAX_GEESE: u32 = 9;

/// The flock in the sky at wall-clock time `t` seconds, if any, with
/// `per_hour` of them on average.
pub fn flock(t: f32, per_hour: f32, seed: u32) -> Option<Flock> {
    if !(per_hour > 0.0 && t.is_finite()) {
        return None;
    }
    let t = f64::from(t).max(0.0);
    let slot = (t / SLOT).floor();
    // Its own hashes, apart from the shooting stars' and the moon's.
    let unit = |salt: u32| stretch_unit(seed, slot as u32, 0x7ed5_5d16 ^ salt);
    if unit(1) >= (f64::from(per_hour) * SLOT / 3600.0).min(1.0) {
        return None;
    }
    let life = 40.0 + 20.0 * unit(2);
    let age = t - slot * SLOT - unit(3) * (SLOT - life);
    if !(0.0..life).contains(&age) {
        return None;
    }
    let beats_per_second = 2.0 + 0.6 * unit(4);
    Some(Flock {
        y: (0.5 + 0.35 * unit(5)) as f32,
        dir: if unit(6) < 0.5 { -1.0 } else { 1.0 },
        progress: (age / life) as f32,
        size: (0.011 + 0.004 * unit(7)) as f32,
        count: 5 + (unit(8) * 5.0) as u32,
        beat: ((age * beats_per_second).fract()) as f32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Flights starting within `hours`, sampled finely enough to see each.
    fn flights(per_hour: f32, seed: u32, hours: u32) -> usize {
        let mut n = 0;
        let mut flying = false;
        for i in 0..hours * 7_200 {
            let now = flock(i as f32 * 0.5, per_hour, seed).is_some();
            n += usize::from(now && !flying);
            flying = now;
        }
        n
    }

    #[test]
    fn flocks_follow_the_rate() {
        let (rare, common) = (flights(1.0, 7, 20), flights(6.0, 7, 10));
        assert!((8..=35).contains(&rare), "{rare} in 20 hours at 1 an hour");
        assert!((40..=85).contains(&common), "{common} in 10 hours at 6 an hour");
    }

    #[test]
    fn a_flock_crosses_the_whole_sky_in_under_a_minute() {
        let (mut lengths, mut run, mut last) = (Vec::new(), 0.0f64, None::<Flock>);
        let mut first_seen = Vec::new();
        for i in 0..72_000 {
            match flock(i as f32 * 0.5, 6.0, 7) {
                Some(f) => {
                    if run == 0.0 {
                        first_seen.push(f.progress);
                    }
                    run += 0.5;
                    last = Some(f);
                }
                None => {
                    if run > 0.0 {
                        lengths.push(run);
                        assert!(last.unwrap().progress > 0.95, "left early at {:?}", last);
                        run = 0.0;
                    }
                }
            }
        }
        assert!(lengths.len() > 40);
        for l in lengths {
            assert!((39.5..=60.5).contains(&l), "a crossing of {l} s");
        }
        assert!(first_seen.iter().all(|&p| p < 0.02), "a flock appeared in mid-sky");
    }

    #[test]
    fn no_flock_at_rate_zero() {
        for rate in [0.0, -1.0, f32::NAN] {
            assert_eq!(flights(rate, 7, 5), 0, "rate {rate}");
        }
    }

    #[test]
    fn a_flock_is_a_small_v_high_in_the_sky() {
        let mut seen = 0;
        for i in 0..72_000 {
            let Some(f) = flock(i as f32 * 0.5, 6.0, 11) else { continue };
            seen += 1;
            assert!((0.5..=0.85).contains(&f.y), "y {}", f.y);
            assert!(f.dir == 1.0 || f.dir == -1.0);
            assert!((0.0..=1.0).contains(&f.progress));
            assert!((0.01..=0.016).contains(&f.size), "size {}", f.size);
            assert!((5..=MAX_GEESE).contains(&f.count), "count {}", f.count);
            assert!((0.0..1.0).contains(&f.beat), "beat {}", f.beat);
        }
        assert!(seen > 1000);
    }

    #[test]
    fn a_flock_keeps_its_height_and_heading_all_the_way_across() {
        let mut firsts = std::collections::HashMap::new();
        for i in 0..72_000 {
            let t = i as f32 * 0.5;
            let Some(f) = flock(t, 6.0, 5) else { continue };
            let key = (t / 300.0) as u32;
            let first = *firsts.entry(key).or_insert((f.y, f.dir, f.count));
            assert_eq!((f.y, f.dir, f.count), first, "slot {key} changed mid-flight");
        }
    }

    #[test]
    fn flock_is_safe_for_any_time() {
        for t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -5.0, 1e30, f32::MAX] {
            if let Some(f) = flock(t, 600.0, 3) {
                assert!([f.y, f.progress, f.size, f.beat].iter().all(|v| v.is_finite()));
            }
        }
    }
}
