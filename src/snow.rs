//! Falling snow comes in spells. A pure function of the saver's clock alone,
//! so every screen snows at once.

use crate::camera::stretch_unit;

/// Each quarter hour or so has one spell.
const SLOT: f64 = 900.0;
/// A spell takes this long to thicken, and to thin away.
const FADE: f64 = 40.0;

/// How heavily it snows, 0..1, `t` seconds after the saver started.
pub fn snowfall(t: f32) -> f32 {
    if !t.is_finite() {
        return 0.0;
    }
    let t = f64::from(t).max(0.0);
    let slot = (t / SLOT).floor();
    let unit = |salt: u32| stretch_unit(0, slot as u32, 0x5a0f_1e2d ^ salt);
    // It starts 1 to 4 minutes into the slot and lasts about 4.
    let age = t - slot * SLOT - (60.0 + 180.0 * unit(1));
    let length = 210.0 + 60.0 * unit(2);
    let level = (age.min(length - age) / FADE).clamp(0.0, 1.0);
    (level * level * (3.0 - 2.0 * level)) as f32
}

/// The clock of the small moving things (flakes, fireflies) repeats after
/// this many seconds; each does a whole number of rounds in it, so nothing
/// jumps when it wraps.
pub const CLOCK_LOOP: f64 = 600.0;

/// Where `t` seconds is in that loop, 0..1.
pub fn loop_clock(t: f32) -> f32 {
    if !t.is_finite() {
        return 0.0;
    }
    ((f64::from(t).max(0.0) % CLOCK_LOOP / CLOCK_LOOP) as f32).min(0.999_999)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A day of samples, ten a second.
    fn day() -> impl Iterator<Item = f32> {
        (0..864_000).map(|i| snowfall(i as f32 * 0.1))
    }

    #[test]
    fn spells_come_now_and_then() {
        let (mut spells, mut snowing, mut on, mut peak) = (0, 0u32, false, 0.0f32);
        for s in day() {
            assert!((0.0..=1.0).contains(&s), "{s}");
            let now = s > 0.0;
            spells += u32::from(now && !on);
            on = now;
            snowing += u32::from(now);
            peak = peak.max(s);
        }
        assert_eq!(spells, 96, "one in every quarter hour");
        let share = f64::from(snowing) / 864_000.0;
        assert!((0.23..=0.31).contains(&share), "snowing {share} of the time");
        assert_eq!(peak, 1.0);
    }

    #[test]
    fn a_spell_fades_in_and_out() {
        let mut last = snowfall(0.0);
        for s in day() {
            assert!((s - last).abs() < 0.01, "a step from {last} to {s}");
            last = s;
        }
    }

    #[test]
    fn the_first_spell_is_soon_but_not_at_once() {
        let first = (0..9000).map(|i| i as f32 * 0.1).find(|&t| snowfall(t) > 0.0);
        let first = first.expect("no snow in the first quarter hour");
        assert!((60.0..=240.0).contains(&first), "first snow at {first} s");
    }

    #[test]
    fn the_clock_loops() {
        assert_eq!(loop_clock(0.0), 0.0);
        assert_eq!(loop_clock(150.0), 0.25);
        assert_eq!(loop_clock(750.0), 0.25);
        for t in [f32::NAN, f32::INFINITY, -5.0, 1e30] {
            assert!((0.0..1.0).contains(&loop_clock(t)), "{t}");
            assert!((0.0..=1.0).contains(&snowfall(t)), "{t}");
        }
    }
}
