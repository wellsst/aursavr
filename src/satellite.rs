//! Satellites: a steady point of light that crosses the sky in a minute or
//! so, now and then fading out partway (it has gone into the Earth's shadow)
//! or flaring briefly. Scheduled like the shooting stars, as a pure function
//! of time and seed, so there is no state.

use crate::camera::stretch_unit;

/// Time is cut into slots of this many seconds, each with at most one pass.
const SLOT: f64 = 600.0;

/// How far past each side of the sky a pass starts and ends (as a fraction of
/// the width from the centre), so it enters and leaves from beyond the edges.
const REACH: f64 = 0.62;

/// A satellite as it is at this moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Satellite {
    /// Where it is in the sky: x as a fraction of the screen's width from
    /// the centre, y in screen heights up from the bottom (the same
    /// coordinates as the moon and the planets).
    pub place: [f32; 2],
    /// How bright it is: about 0.6 when steady, up to about 2.2 in a flare,
    /// 0 when it is not lit.
    pub glow: f32,
}

/// The satellite crossing the sky at wall-clock time `t` seconds, if any,
/// with `per_hour` passes on average.
pub fn satellite(t: f32, per_hour: f32, seed: u32) -> Option<Satellite> {
    if !(per_hour > 0.0 && t.is_finite()) {
        return None;
    }
    let t = f64::from(t).max(0.0);
    let slot = (t / SLOT).floor();
    // Its own hashes, apart from the meteors' and the foreground's.
    let unit = |salt: u32| stretch_unit(seed, slot as u32, 0x3c6e_f372 ^ salt);
    if unit(1) >= (f64::from(per_hour) * SLOT / 3600.0).min(1.0) {
        return None;
    }
    let life = 55.0 + 40.0 * unit(2);
    let age = t - slot * SLOT - unit(3) * (SLOT - life);
    if !(0.0..life).contains(&age) {
        return None;
    }
    let progress = age / life;
    let side = if unit(4) < 0.5 { -1.0 } else { 1.0 };
    let x = side * REACH * (2.0 * progress - 1.0);
    // A gentle slope across the upper sky.
    let slope = 0.3 * unit(5) - 0.15;
    let y = (0.45 + 0.4 * unit(6) + slope * (2.0 * progress - 1.0)).clamp(0.3, 1.0);

    // It lights up as it leaves the shadow and fades as it enters it again.
    let mut glow = (0.55 + 0.1 * unit(7)) * (progress / 0.06).min(1.0).powi(2);
    glow *= ((1.0 - progress) / 0.06).clamp(0.0, 1.0).powi(2);
    // Some go dark partway across.
    if unit(8) < 0.35 {
        let gone = 0.5 + 0.3 * unit(9);
        glow *= (1.0 - (progress - gone) * life / 2.5).clamp(0.0, 1.0);
    }
    // It tumbles a little.
    glow *= 1.0 + 0.12 * (age * (0.9 + 0.5 * unit(10))).sin();
    // Some flare for a couple of seconds, once.
    if unit(11) < 0.25 {
        let at = (0.3 + 0.4 * unit(12)) * life;
        glow += 1.6 * (-((age - at) / 1.2).powi(2) / 2.0).exp() * glow.min(1.0).max(0.0).sqrt();
    }
    Some(Satellite { place: [x as f32, y as f32], glow: glow.max(0.0) as f32 })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every pass in the first slot of a seed, sampled every `step` seconds.
    fn pass(seed: u32, step: f32) -> Vec<Satellite> {
        let mut t = 0.0;
        let mut out = Vec::new();
        while t < SLOT as f32 {
            if let Some(s) = satellite(t, 3600.0 / SLOT as f32, seed) {
                out.push(s);
            }
            t += step;
        }
        out
    }

    #[test]
    fn none_without_a_rate_or_with_a_bad_time() {
        for per_hour in [0.0, -1.0, f32::NAN] {
            assert_eq!(satellite(100.0, per_hour, 1), None);
        }
        for t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(satellite(t, 4.0, 1), None);
        }
        // A negative time is treated as zero, and never panics.
        let _ = satellite(-5.0, 4.0, 1);
        let _ = satellite(f32::MAX, 4.0, 1);
    }

    #[test]
    fn passes_come_at_about_the_asked_rate() {
        // One pass a slot is certain at 6 an hour.
        for seed in 0..40 {
            assert!(!pass(seed, 4.0).is_empty(), "seed {seed}: no pass at one a slot");
        }
        // At 3 an hour, about half the slots have one.
        let slots = 600;
        let with = (0..slots)
            .filter(|&n| {
                (0..SLOT as usize / 5).any(|k| satellite(n as f32 * SLOT as f32 + k as f32 * 5.0 + 1.0, 3.0, 9).is_some())
            })
            .count();
        assert!((240..=360).contains(&with), "{with} of {slots} slots had a pass");
    }

    #[test]
    fn a_pass_crosses_the_whole_sky_in_a_minute_or_so() {
        for seed in 0..30 {
            let seen = pass(seed, 0.5);
            let (first, last) = (seen.first().unwrap(), seen.last().unwrap());
            assert!(first.place[0].abs() > 0.55 && last.place[0].abs() > 0.55, "seed {seed}: {first:?} to {last:?}");
            assert!(first.place[0] * last.place[0] < 0.0, "seed {seed}: it turned back");
            let secs = seen.len() as f32 * 0.5;
            assert!((54.0..=96.0).contains(&secs), "seed {seed}: {secs} s");
            for s in &seen {
                assert!((0.29..=1.01).contains(&s.place[1]), "seed {seed}: y {}", s.place[1]);
            }
        }
    }

    #[test]
    fn a_pass_moves_and_brightens_smoothly() {
        for seed in 0..60 {
            let seen = pass(seed, 0.25);
            for pair in seen.windows(2) {
                assert!((pair[1].place[0] - pair[0].place[0]).abs() < 0.01, "seed {seed}: it jumped");
                assert!((pair[1].place[1] - pair[0].place[1]).abs() < 0.01, "seed {seed}: it jumped");
                assert!((pair[1].glow - pair[0].glow).abs() < 0.35, "seed {seed}: {:?}", pair);
            }
            for s in &seen {
                assert!(s.glow.is_finite() && (0.0..=2.6).contains(&s.glow), "seed {seed}: glow {}", s.glow);
            }
        }
    }

    #[test]
    fn most_pass_steadily_some_flare_and_some_go_dark() {
        let (mut flares, mut dark, mut steady) = (0, 0, 0);
        for seed in 0..200 {
            let seen = pass(seed, 0.5);
            let peak = seen.iter().map(|s| s.glow).fold(0.0, f32::max);
            let mid_dark = seen[seen.len() / 8..seen.len() * 7 / 8].iter().any(|s| s.glow < 0.02);
            if peak > 1.2 {
                flares += 1;
            } else if mid_dark {
                dark += 1;
            } else {
                steady += 1;
            }
        }
        assert!((20..=80).contains(&flares), "{flares} flares of 200");
        assert!((20..=100).contains(&dark), "{dark} went dark of 200");
        assert!(steady > 70, "only {steady} steady passes of 200");
    }
}
