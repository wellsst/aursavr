//! The moon's phase, worked out from the date alone (no network, no place),
//! and where the moon hangs.

use crate::calendar::Date;
use crate::camera::stretch_unit;

/// The mean time from one new moon to the next, in days. The real one runs
/// up to about half a day early or late, which a screensaver can ignore.
const SYNODIC_DAYS: f64 = 29.530_588_853;

/// A new moon (universal time) to count from: 6 January 2000, 18:14.
const NEW_MOON_EPOCH: (i32, u8, u8, f64) = (2000, 1, 6, 18.0 + 14.0 / 60.0);

/// Whole days from 1 January 1970 to a calendar day, counting the Gregorian
/// calendar backwards and forwards without end.
fn days_from_civil(year: i32, month: u8, day: u8) -> i64 {
    let year = i64::from(year) - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let month = i64::from(month);
    let shifted = (month + 9) % 12; // March is 0.
    let day_of_year = (153 * shifted + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The phase at `hour` (hours into the day, universal time) on a day.
fn phase_at(year: i32, month: u8, day: u8, hour: f64) -> f32 {
    let (ey, em, ed, eh) = NEW_MOON_EPOCH;
    let since = (days_from_civil(year, month, day) - days_from_civil(ey, em, ed)) as f64
        + (hour - eh) / 24.0;
    (since / SYNODIC_DAYS).rem_euclid(1.0) as f32
}

/// The phase at noon on a day: 0 is new, 0.25 first quarter (waxing, the
/// right side lit in the northern hemisphere), 0.5 full, 0.75 last quarter.
pub fn phase(year: i32, month: u8, day: u8) -> f32 {
    let p = phase_at(year, month, day, 12.0);
    // A phase just under 1 can round up to 1 in f32.
    if p >= 1.0 {
        0.0
    } else {
        p
    }
}

/// The share of the moon's face that is lit at `phase`, 0 to 1.
pub fn lit(phase: f32) -> f32 {
    (1.0 - (std::f32::consts::TAU * phase).cos()) * 0.5
}

/// How the moon looks beyond its phase: tinted (red in an eclipse, orange at
/// the harvest), larger (low and golden, as the moon looks), or ringed by a
/// halo of thin cloud.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MoonLook {
    /// Multiplies the moon's light, linear.
    pub tint: [f32; 3],
    /// Multiplies its radius.
    pub scale: f32,
    /// The strength of a halo ring round it, 0 for none.
    pub ring: f32,
}

impl MoonLook {
    pub const PLAIN: MoonLook = MoonLook { tint: [1.0; 3], scale: 1.0, ring: 0.0 };
}

/// Lunar eclipses 2026 to 2035 (NASA's catalogue, checked 2026-12-25): total
/// ones, which turn the moon red, and partial ones, which darken and warm it.
const TOTAL_ECLIPSES: [(i32, u8, u8); 8] = [
    (2026, 3, 3), (2028, 12, 31), (2029, 6, 26), (2029, 12, 20),
    (2032, 4, 25), (2032, 10, 18), (2033, 4, 14), (2033, 10, 8),
];
const PARTIAL_ECLIPSES: [(i32, u8, u8); 6] = [
    (2026, 8, 28), (2028, 1, 12), (2028, 7, 6), (2030, 6, 15), (2034, 9, 28), (2035, 8, 19),
];

/// The calendar day (days since 1970-01-01) of the full moon that ends cycle
/// `k` (counted from the epoch), by the mean cycle.
fn full_moon_day(k: i64) -> i64 {
    let (ey, em, ed, eh) = NEW_MOON_EPOCH;
    let epoch = days_from_civil(ey, em, ed) as f64 + eh / 24.0;
    (epoch + (k as f64 + 0.5) * SYNODIC_DAYS).floor() as i64
}

/// The full moon whose night `day` is (the day itself or the one after, as
/// the mean cycle can be most of a day off), as its own day.
fn full_moon_of(day: i64) -> Option<(i64, i64)> {
    let (ey, em, ed, _) = NEW_MOON_EPOCH;
    let since = (day - days_from_civil(ey, em, ed)) as f64;
    let k = (since / SYNODIC_DAYS - 0.5).round() as i64;
    let fm = full_moon_day(k);
    ((fm..=fm + 1).contains(&day)).then_some((k, fm))
}

/// Whether `date` is within a day after one of `table` (an eclipse is on the
/// night of its date or the one before, depending on where you are).
fn eclipse_night(date: Date, table: &[(i32, u8, u8)]) -> bool {
    let is = |d: Date| table.iter().any(|&(year, month, day)| d.year == year && d.month == month && d.day == day);
    is(date) || is(crate::festivals::from_days(crate::festivals::days(date.year, date.month, date.day) + 1))
}

/// The moon's look on `date`.
pub fn look(date: Date) -> MoonLook {
    let plain = MoonLook::PLAIN;
    if eclipse_night(date, &TOTAL_ECLIPSES) {
        return MoonLook { tint: [0.52, 0.14, 0.07], ..plain };
    }
    if eclipse_night(date, &PARTIAL_ECLIPSES) {
        return MoonLook { tint: [0.92, 0.6, 0.45], ..plain };
    }
    // A feast whose moon is the point of it.
    if matches!(crate::festivals::days_from_mid_autumn(date), Some(0)) {
        return MoonLook { tint: [1.0, 0.9, 0.7], scale: 1.2, ring: 0.0 };
    }
    let today = crate::festivals::days(date.year, date.month, date.day);
    let Some((k, full)) = full_moon_of(today) else {
        return plain;
    };
    // The full moon nearest the autumn equinox is the harvest moon, the next
    // the hunter's; low in the sky they look large and golden.
    let off = full - crate::festivals::days(date.year, 9, 23);
    if off.abs() <= 14 {
        return MoonLook { tint: [1.0, 0.78, 0.55], scale: 1.2, ring: 0.0 };
    }
    if (15..=44).contains(&off) {
        return MoonLook { tint: [1.0, 0.84, 0.64], scale: 1.12, ring: 0.0 };
    }
    // The second full moon in a month is a blue moon.
    let (this, last) = (crate::festivals::from_days(full), crate::festivals::from_days(full_moon_day(k - 1)));
    if (this.year, this.month) == (last.year, last.month) {
        return MoonLook { tint: [0.8, 0.9, 1.12], ..plain };
    }
    // November's full moon is the lantern festivals' (Loy Krathong, Yi Peng).
    if this.month == 11 {
        return MoonLook { tint: [1.0, 0.93, 0.8], scale: 1.1, ring: 0.0 };
    }
    plain
}

/// Thinner than this and the moon is not worth drawing.
const SLIVER: f32 = 0.03;

/// The moon as the renderer draws it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moon {
    /// 0 new, 0.25 first quarter, 0.5 full, 0.75 last quarter.
    pub phase: f32,
    /// Where it hangs in the sky, which drifts with the stars: x as a
    /// fraction of the screen's width from the centre, y in screen heights
    /// up from the bottom.
    pub place: [f32; 2],
    /// Its radius in screen heights.
    pub radius: f32,
}

/// Where the moon hangs over a screen with `seed`, whatever its phase and
/// whether it shows at all (see [`Moon::place`]). Things that share its part of
/// the sky keep clear of this, so that they do not move as the moon comes and
/// goes.
pub fn place(seed: u32) -> [f32; 2] {
    // Its own hashes, apart from the meteors' and the foreground's.
    let unit = |salt: u32| stretch_unit(seed, 0, 0x5bd1_e995 ^ salt);
    [(0.6 * unit(1) - 0.3) as f32, (0.62 + 0.2 * unit(2)) as f32]
}

/// The moon over a screen with `seed`, or `None` when there is nothing to
/// see (a new moon, or a phase that is not one). Each screen has its own
/// sky, so its own place for the moon; a place holds still for good.
pub fn moon(phase: f32, seed: u32) -> Option<Moon> {
    if !(0.0..1.0).contains(&phase) || lit(phase) < SLIVER {
        return None;
    }
    Some(Moon { phase, place: place(seed), radius: 0.022 })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Published new and full moons (USNO, to the minute; the page gave no time
    /// zone, and the tests only need them to within a day):
    /// year, month, day, hour, minute, and whether it is the full moon.
    const MOONS: [(i32, u8, u8, u8, u8, bool); 24] = [
        (2000, 1, 6, 18, 14, false),
        (2000, 1, 21, 4, 40, true),
        (2000, 2, 5, 13, 3, false),
        (2000, 2, 19, 16, 27, true),
        (2026, 1, 3, 10, 3, true),
        (2026, 1, 18, 19, 52, false),
        (2026, 6, 15, 2, 54, false),
        (2026, 6, 29, 23, 56, true),
        (2026, 12, 9, 0, 52, false),
        (2026, 12, 24, 1, 28, true),
        (2027, 1, 7, 20, 24, false),
        (2027, 1, 22, 12, 17, true),
        (2027, 7, 4, 3, 2, false),
        (2027, 7, 18, 15, 45, true),
        (2027, 12, 13, 16, 9, true),
        (2027, 12, 27, 20, 12, false),
        (2035, 1, 9, 15, 3, false),
        (2035, 1, 23, 20, 16, true),
        (2035, 2, 8, 8, 22, false),
        (2035, 2, 22, 8, 54, true),
        (2026, 8, 12, 17, 37, false),
        (2026, 8, 28, 4, 18, true),
        (2027, 3, 8, 9, 29, false),
        (2027, 3, 22, 10, 44, true),
    ];

    /// How far apart two phases are around the cycle, 0 to 0.5.
    fn apart(a: f32, b: f32) -> f32 {
        let d = (a - b).rem_euclid(1.0);
        d.min(1.0 - d)
    }

    #[test]
    fn phase_matches_published_new_and_full_moons() {
        // The phase is for the day's noon, so it can be half a day off the
        // exact minute; the mean cycle can be most of another day off the
        // true one. Allow 1.5 days of the 29.5.
        for (y, m, d, _, _, full) in MOONS {
            let want = if full { 0.5 } else { 0.0 };
            let got = phase(y, m, d);
            assert!(apart(got, want) < 1.5 / 29.53, "{y}-{m}-{d}: phase {got}, want about {want}");
        }
    }

    #[test]
    fn phase_is_a_fraction_and_runs_forward() {
        let mut last = phase(2026, 12, 1);
        let mut wraps = 0;
        for day in 2..=31 {
            let now = phase(2026, 12, day);
            assert!((0.0..1.0).contains(&now), "12-{day}: {now}");
            if now < last {
                wraps += 1;
            } else {
                assert!(now - last < 0.06, "12-{day} jumped from {last} to {now}");
            }
            last = now;
        }
        assert_eq!(wraps, 1, "one new moon in the month's last 30 days");
    }

    #[test]
    fn the_lit_share_runs_from_nothing_to_all_and_back() {
        for (phase, want) in [(0.0, 0.0), (0.25, 0.5), (0.5, 1.0), (0.75, 0.5), (1.0, 0.0)] {
            assert!((lit(phase) - want).abs() < 1e-5, "phase {phase}: {}", lit(phase));
        }
    }

    #[test]
    fn a_new_moon_is_not_drawn_and_the_rest_are() {
        for phase in [0.0, 0.01, 0.99, 1.0, f32::NAN, f32::INFINITY, -0.2, 1.7] {
            assert_eq!(moon(phase, 3), None, "phase {phase}");
        }
        for phase in [0.1, 0.25, 0.5, 0.75, 0.9] {
            assert_eq!(moon(phase, 3).map(|m| m.phase), Some(phase));
        }
    }

    #[test]
    fn the_moon_hangs_in_the_upper_sky_and_each_screen_has_its_own_place() {
        let mut places = std::collections::HashSet::new();
        for seed in 0..200 {
            let m = moon(0.5, seed).unwrap();
            assert!(m.place[0].abs() <= 0.3, "x {}", m.place[0]);
            assert!((0.62..=0.82).contains(&m.place[1]), "y {}", m.place[1]);
            assert!((0.015..=0.03).contains(&m.radius), "radius {}", m.radius);
            places.insert((m.place[0].to_bits(), m.place[1].to_bits()));
        }
        assert!(places.len() > 150, "only {} places in 200 seeds", places.len());
        assert_eq!(moon(0.5, 9), moon(0.5, 9), "the same screen keeps its moon where it is");
    }

    #[test]
    fn phase_handles_leap_days_and_far_years() {
        for (y, m, d) in [(2024, 2, 29), (2000, 2, 29), (1999, 12, 31), (2100, 3, 1), (1900, 1, 1)] {
            assert!((0.0..1.0).contains(&phase(y, m, d)), "{y}-{m}-{d}");
        }
    }

    fn on(year: i32, month: u8, day: u8) -> MoonLook {
        look(Date { year, month, day })
    }

    #[test]
    fn a_total_eclipse_turns_the_moon_red_for_two_nights_and_a_partial_one_warm() {
        for (m, d) in [(3, 2), (3, 3)] {
            let t = on(2026, m, d).tint;
            assert!(t[0] > 2.5 * t[2] && t[0] < 0.8, "3-{d}: {t:?}");
        }
        assert_eq!(on(2026, 3, 10), MoonLook::PLAIN);
        let partial = on(2026, 8, 28).tint;
        assert!(partial[0] > partial[2] && partial[0] > 0.8, "{partial:?}");
    }

    #[test]
    fn each_year_has_a_harvest_moon_and_the_blue_moon_of_2026_is_at_the_end_of_may() {
        let year = |y: i32| -> Vec<(u8, u8, MoonLook)> {
            (crate::festivals::days(y, 1, 1)..crate::festivals::days(y + 1, 1, 1))
                .map(crate::festivals::from_days)
                .map(|d| (d.month, d.day, look(d)))
                .collect()
        };
        for y in [2026, 2027, 2028, 2030] {
            let all = year(y);
            let harvest: Vec<_> = all.iter().filter(|(_, _, l)| l.scale == 1.2 && l.tint[2] < 0.6).collect();
            assert!((1..=2).contains(&harvest.len()), "{y}: {harvest:?}");
            assert!(matches!(harvest[0].0, 9 | 10), "{y}: {:?}", harvest[0]);
        }
        let blue: Vec<_> = year(2026).into_iter().filter(|(_, _, l)| l.tint[2] > 1.0).collect();
        assert!((1..=2).contains(&blue.len()), "{blue:?}");
        assert!(blue.iter().all(|b| b.0 == 5 && b.1 >= 29 || b.0 == 6 && b.1 <= 2), "{blue:?}");
    }

    #[test]
    fn the_mid_autumn_moon_is_big_and_warm_on_the_night_only() {
        // Mid-Autumn 2026 is 25 September.
        let night = on(2026, 9, 25);
        assert!(night.scale > 1.1 && night.tint[2] < night.tint[0]);
        assert_eq!(on(2026, 9, 23).scale, 1.0);
    }
}
