//! Fireworks: a few independent lanes, each with at most one burst at a time,
//! so bursts can overlap. A pure function of time and seed, like the shooting
//! stars, so there is no state.

use crate::camera::stretch_unit;
use crate::festivals::FireworkPalette;

/// How many bursts can show at once on a screen.
pub const LANES: usize = 3;

/// Time is cut into slots of this many seconds, each lane with at most one
/// burst in each.
const SLOT: f64 = 5.0;

/// One burst as it is at this moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Burst {
    /// Where it burst: x as a fraction of the screen's width from the centre
    /// (-0.5..0.5), y in screen heights up from the bottom.
    pub center: [f32; 2],
    /// How far its sparks fly, in screen heights.
    pub radius: f32,
    /// How far through its life it is, 0..1.
    pub age: f32,
    /// Its colour, linear.
    pub color: [f32; 3],
    /// Varies the sparks from burst to burst, 0..1.
    pub seed: f32,
}

/// The bursts showing at wall-clock time `t` seconds, with `per_minute` of
/// them on average, each about `radius` across.
pub fn fireworks(t: f32, per_minute: f32, radius: f32, seed: u32) -> [Option<Burst>; LANES] {
    fireworks_in(t, per_minute, radius, seed, FireworkPalette::Mixed)
}

/// The same, with the bursts' colours taken from `palette`.
pub fn fireworks_in(t: f32, per_minute: f32, radius: f32, seed: u32, palette: FireworkPalette) -> [Option<Burst>; LANES] {
    if !(per_minute > 0.0 && radius > 0.0 && t.is_finite()) {
        return [None; LANES];
    }
    let t = f64::from(t).max(0.0);
    std::array::from_fn(|lane| burst(t, per_minute, radius, seed, lane as u32, palette))
}

fn burst(t: f64, per_minute: f32, radius: f32, seed: u32, lane: u32, palette: FireworkPalette) -> Option<Burst> {
    // Each lane's slots start at its own time, so the lanes do not march
    // in step.
    let t = t + f64::from(lane) * SLOT / LANES as f64;
    let slot = (t / SLOT).floor();
    let unit = |salt: u32| stretch_unit(seed, slot as u32, 0x3c6e_f372 ^ (lane << 8) ^ salt);
    if unit(1) >= (f64::from(per_minute) * SLOT / 60.0 / LANES as f64).min(1.0) {
        return None;
    }
    let life = 2.2 + 0.8 * unit(2);
    let age = t - slot * SLOT - unit(3) * (SLOT - life);
    if !(0.0..life).contains(&age) {
        return None;
    }
    // Small ones stay low, as if far off; big ones reach higher.
    let big = f64::from((radius - 0.045) / (0.111 - 0.045)).clamp(0.0, 1.0);
    let low = 0.34 + 0.06 * big;
    let high = 0.44 + 0.22 * big;
    Some(Burst {
        center: [(0.9 * unit(4) - 0.45) as f32, (low + (high - low) * unit(5)) as f32],
        radius: radius * (0.8 + 0.35 * unit(6)) as f32,
        age: ((age / life) as f32).min(0.999_999),
        color: {
            let colours = palette.colours();
            colours[((unit(7) * colours.len() as f64) as usize).min(colours.len() - 1)]
        },
        seed: unit(8) as f32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every burst seen in an hour, once each, and the most seen at once.
    fn hour(per_minute: f32, radius: f32, seed: u32) -> (Vec<Burst>, usize) {
        let mut seen: Vec<Burst> = Vec::new();
        let mut most = 0;
        for i in 0..36_000 {
            let now = fireworks(i as f32 * 0.1, per_minute, radius, seed);
            most = most.max(now.iter().flatten().count());
            for b in now.into_iter().flatten() {
                if !seen.iter().rev().take(8).any(|s| s.center == b.center) {
                    seen.push(b);
                }
            }
        }
        (seen, most)
    }

    #[test]
    fn bursts_follow_the_rate() {
        let (peak, together) = hour(12.0, 0.11, 7);
        assert!((600..=840).contains(&peak.len()), "{} in an hour at 12 a minute", peak.len());
        assert_eq!(together, LANES, "bursts never overlapped fully");
        let (teaser, _) = hour(1.0, 0.05, 7);
        assert!((40..=85).contains(&teaser.len()), "{} in an hour at 1 a minute", teaser.len());
    }

    #[test]
    fn no_bursts_without_a_rate() {
        for rate in [0.0, -1.0, f32::NAN] {
            assert!(hour(rate, 0.1, 7).0.is_empty(), "rate {rate}");
        }
    }

    #[test]
    fn bursts_are_in_the_sky_and_of_the_asked_size() {
        for (radius, highest) in [(0.045, 0.45), (0.111, 0.67)] {
            let (all, _) = hour(12.0, radius, 11);
            assert!(all.len() > 100);
            for b in &all {
                assert!(b.center[0].abs() <= 0.45, "{b:?}");
                assert!((0.34..=highest).contains(&b.center[1]), "{b:?}");
                assert!((0.8 * radius..=1.15 * radius).contains(&b.radius), "{b:?}");
                assert!((0.0..1.0).contains(&b.age), "{b:?}");
                assert!((0.0..=1.0).contains(&b.seed), "{b:?}");
            }
            let colors: std::collections::HashSet<_> =
                all.iter().map(|b| b.color.map(f32::to_bits)).collect();
            assert!(colors.len() >= 5, "only {} colours", colors.len());
        }
    }

    #[test]
    fn a_burst_lasts_a_couple_of_seconds() {
        let (mut ages, mut steps) = (Vec::new(), 0u32);
        // One lane on its own, at a rate low enough to see it end.
        for i in 0..360_000 {
            match fireworks(i as f32 * 0.01, 3.0, 0.1, 5)[0] {
                Some(_) => steps += 1,
                None if steps > 0 => {
                    ages.push(f64::from(steps) * 0.01);
                    steps = 0;
                }
                None => {}
            }
        }
        assert!(ages.len() > 20);
        for a in ages {
            assert!((2.1..=3.1).contains(&a), "a burst of {a} s");
        }
    }

    #[test]
    fn fireworks_are_safe_for_any_time() {
        for t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -5.0, 1e30, f32::MAX] {
            for b in fireworks(t, 12.0, 0.1, 3).into_iter().flatten() {
                assert!([b.center[0], b.center[1], b.radius, b.age].iter().all(|v| v.is_finite()));
            }
        }
    }
}
