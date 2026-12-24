//! What the time of year asks the scene to show: a date in, a strength for
//! each occasional item out. Northern hemisphere.

/// A day of the year, without the year.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Date {
    pub month: u8,
    pub day: u8,
}

/// How much of each occasional item a day shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Occasion {
    /// The cabin and its window, 0 (no cabin) to 1.
    pub window: f32,
    /// The share of the fairy lights that are lit, 0 to 1.
    pub lights: f32,
    /// The Christmas village's second cabin, 0 (not there) to 1: how brightly
    /// its windows shine.
    pub village: f32,
    /// The Star of Bethlehem, 0 (not in the sky) to 1: how brightly it shines.
    pub bethlehem: f32,
    /// Father Christmas's sleigh crossing the sky per hour, on average, on
    /// each screen (12 or more is one every five minutes, as often as it can).
    pub sleigh_per_hour: f32,
    /// Shooting stars per minute, on average, on each screen.
    pub meteors_per_minute: f32,
    /// Firework bursts per minute, on average, on each screen.
    pub fireworks_per_minute: f32,
    /// How far a burst's sparks fly, in screen heights.
    pub burst_radius: f32,
    /// How much snow lies on the ground, 0 to 1; it can fall while any lies.
    pub snow: f32,
    /// How many of the summer's fireflies are out, 0 to 1.
    pub fireflies: f32,
    /// How far into Halloween it is, 0 to 1: pumpkins and then bats.
    pub halloween: f32,
    /// Flocks of geese crossing the sky per hour, on average, on each screen.
    pub geese_per_hour: f32,
    /// Loons crossing a lake per hour, on average (zero while the ice is on).
    pub loons_per_hour: f32,
}

impl Occasion {
    /// Nothing at all.
    pub const NONE: Occasion = Occasion {
        window: 0.0,
        lights: 0.0,
        village: 0.0,
        bethlehem: 0.0,
        sleigh_per_hour: 0.0,
        meteors_per_minute: 0.0,
        fireworks_per_minute: 0.0,
        burst_radius: 0.0,
        snow: 0.0,
        fireflies: 0.0,
        halloween: 0.0,
        geese_per_hour: 0.0,
        loons_per_hour: 0.0,
    };
}

/// Month lengths, February with its leap day.
const MONTH_DAYS: [u8; 12] = [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
const YEAR_DAYS: u16 = 366;

/// Shooting stars per minute on an ordinary night.
const BASE_RATE: f32 = 0.2;
/// A shower builds (and dies away) over this many days.
const SHOWER_REACH: f32 = 4.0;

/// The real meteor showers: peak (month, day) and shooting stars per minute
/// then. The rate is for the look of it, not an astronomer's count.
const SHOWERS: [(u8, u8, f32); 9] = [
    (1, 3, 1.0),    // Quadrantids
    (4, 22, 0.6),   // Lyrids
    (5, 6, 0.75),   // eta Aquariids
    (7, 30, 0.6),   // Delta Aquariids
    (8, 12, 1.25),  // Perseids
    (10, 21, 0.75), // Orionids
    (11, 17, 0.75), // Leonids
    (12, 14, 1.25), // Geminids
    (12, 22, 0.6),  // Ursids
];

/// Fireworks by how many days a date is from New Year's Eve or Day (0 on
/// both): bursts per minute on each screen, and how far their sparks fly in
/// screen heights. Occasional small ones far off, a show on the two days.
const FIREWORKS: [(f32, f32); 11] = [
    (12.0, 0.111),
    (2.0, 0.063),
    (1.75, 0.060),
    (1.5, 0.057),
    (1.25, 0.054),
    (1.0, 0.052),
    (0.8, 0.050),
    (0.6, 0.049),
    (0.45, 0.048),
    (0.3, 0.047),
    (0.125, 0.045),
];

fn fireworks(date: Date) -> (f32, f32) {
    let apart = match (date.month, date.day) {
        (12, d @ 21..=31) => 31 - d,
        (1, d @ 1..=11) => d - 1,
        _ => return (0.0, 0.0),
    };
    FIREWORKS[usize::from(apart)]
}

/// Snow on the ground: a dusting on 1 December that builds to full cover on
/// the 24th, lies through January and thins away through February.
fn snow(date: Date) -> f32 {
    match (date.month, date.day) {
        (12, d @ 1..=23) => 0.25 + 0.75 * f32::from(d - 1) / 23.0,
        (12, _) | (1, _) => 1.0,
        (2, d) => 1.0 - f32::from(d) / 30.0,
        _ => 0.0,
    }
}

/// Fireflies: a few on 1 June, the full number from the 21st to the end of
/// July, thinning through August.
fn fireflies(date: Date) -> f32 {
    match (date.month, date.day) {
        (6, d @ 1..=20) => 0.2 + 0.8 * f32::from(d - 1) / 20.0,
        (6, _) | (7, _) => 1.0,
        (8, d) => 1.0 - f32::from(d) / 32.0,
        _ => 0.0,
    }
}

/// Halloween: the first pumpkin on 17 October, six of the seven by the 30th,
/// the last one only on the night itself, then one fewer each night to the
/// 6th of November.
fn halloween(date: Date) -> f32 {
    match (date.month, date.day) {
        (10, d @ 17..=30) => 6.0 * f32::from(d - 16) / 98.0,
        (10, 31) => 1.0,
        (11, d @ 1..=6) => 1.0 - f32::from(d) / 7.0,
        _ => 0.0,
    }
}

/// How many days either side of a peak the geese's migration reaches.
const MIGRATION_REACH: f32 = 21.0;

/// The geese's two migrations: peak (month, day) and flocks per hour then.
/// The rate is for the look of it: rare even at the peak.
const MIGRATIONS: [(u8, u8, f32); 2] = [
    (4, 5, 6.0),   // spring, north
    (10, 10, 5.0), // autumn, south
];

/// Geese cross the sky only while they migrate, building over three weeks to
/// each peak and dying away over three more.
fn geese(date: Date) -> f32 {
    let today = day_of_year(date);
    let mut rate = 0.0f32;
    for (month, day, peak) in MIGRATIONS {
        let apart = today.abs_diff(day_of_year(Date { month, day }));
        let apart = f32::from(apart.min(YEAR_DAYS - apart));
        rate = rate.max(peak * (1.0 - apart / MIGRATION_REACH).max(0.0));
    }
    rate
}

/// Loons stay on the northern lakes from the ice going out to its return:
/// arriving over 25 April to 20 May, all summer, and leaving over 15 September
/// to 20 October, at their busiest 1.5 a pass an hour.
fn loons(date: Date) -> f32 {
    let today = f32::from(day_of_year(date));
    let day = |month, day| f32::from(day_of_year(Date { month, day }));
    let arriving = ((today - day(4, 25)) / (day(5, 20) - day(4, 25))).clamp(0.0, 1.0);
    let leaving = ((day(10, 20) - today) / (day(10, 20) - day(9, 15))).clamp(0.0, 1.0);
    1.5 * arriving.min(leaving)
}

/// The occasion on `date`.
pub fn occasion(date: Date) -> Occasion {
    let (fireworks_per_minute, burst_radius) = fireworks(date);
    Occasion {
        window: window(date),
        lights: lights(date),
        village: village(date),
        bethlehem: bethlehem(date),
        sleigh_per_hour: sleigh(date),
        meteors_per_minute: meteor_rate(date),
        fireworks_per_minute,
        burst_radius,
        snow: snow(date),
        fireflies: fireflies(date),
        halloween: halloween(date),
        geese_per_hour: geese(date),
        loons_per_hour: loons(date),
    }
}

/// The Star of Bethlehem: it rises on Christmas Eve and shines brighter
/// through the twelve days of Christmas, brightest on Epiphany (6 January),
/// then is gone.
fn bethlehem(date: Date) -> f32 {
    match (date.month, date.day) {
        (12, 24) => 0.5,
        (12, 25..=31) => 0.7,
        (1, 1..=5) => 0.85,
        (1, 6) => 1.0,
        _ => 0.0,
    }
}

/// The sleigh: a rumour on the 22nd, more on the 23rd, about every five
/// minutes on Christmas Eve, then still now and then through the days to the
/// year's end, with the New Year's celebrations (every ten minutes on the
/// 31st and 1 January), and a last few to Twelfth Night.
fn sleigh(date: Date) -> f32 {
    match (date.month, date.day) {
        (12, 22) => 1.0,
        (12, 23) => 3.0,
        (12, 24) => 12.0,
        (12, 25) => 6.0,
        (12, 26..=30) => 3.0,
        (12, 31) | (1, 1) => 6.0,
        (1, 2..=3) => 3.0,
        (1, 4..=6) => 1.0,
        _ => 0.0,
    }
}

/// Dim through early December, lit from the twelve nights before Christmas
/// to Twelfth Night, and a little lower for the rest of the winter.
fn window(date: Date) -> f32 {
    match (date.month, date.day) {
        (12, 1..=12) => 0.5,
        (12, _) | (1, 1..=5) => 1.0,
        (1, _) | (2, _) => 0.7,
        // (Out for Halloween too, then away until December.)
        (10, 17..=31) | (11, 1..=6) => 0.7,
        _ => 0.0,
    }
}

/// The village's second cabin: out on 20 December, with brighter windows each
/// night to Christmas, then fading slowly, a last glimmer on 18 January.
fn village(date: Date) -> f32 {
    match (date.month, date.day) {
        (12, d @ 20..=24) => 0.2 + 0.16 * f32::from(d - 20),
        (12, 25..=31) => 1.0,
        (1, d @ 1..=18) => 1.0 - f32::from(d) / 19.0,
        _ => 0.0,
    }
}

/// Twelve nights of more lights up to Christmas, a little thinner towards
/// New Year, then going out slowly to the last on 17 January.
fn lights(date: Date) -> f32 {
    match (date.month, date.day) {
        (12, d @ 13..=24) => f32::from(d - 12) / 13.0,
        (12, 25 | 26) => 1.0,
        (12, d @ 27..=31) => 1.0 - 0.04 * f32::from(d - 26),
        (1, d @ 1..=17) => 0.8 * (1.0 - f32::from(d) / 18.0),
        _ => 0.0,
    }
}

fn day_of_year(date: Date) -> u16 {
    let before: u16 = MONTH_DAYS.iter().take(usize::from(date.month.saturating_sub(1))).map(|&d| u16::from(d)).sum();
    before + u16::from(date.day)
}

fn meteor_rate(date: Date) -> f32 {
    let today = day_of_year(date);
    let mut rate = BASE_RATE;
    for (month, day, peak) in SHOWERS {
        let apart = today.abs_diff(day_of_year(Date { month, day }));
        let apart = f32::from(apart.min(YEAR_DAYS - apart));
        rate = rate.max(BASE_RATE + (peak - BASE_RATE) * (1.0 - apart / SHOWER_REACH).max(0.0));
    }
    rate
}

/// A date written `MM-DD`, or `None` if it is not one.
pub fn parse_date(s: &str) -> Option<Date> {
    let (month, day) = s.trim().split_once('-')?;
    let month: u8 = month.parse().ok()?;
    let day: u8 = day.parse().ok()?;
    let days = *MONTH_DAYS.get(usize::from(month.checked_sub(1)?))?;
    (1..=days).contains(&day).then_some(Date { month, day })
}

/// Today's date here: `AURSAVR_DATE` (`MM-DD`) if it names one, else the
/// local date. `None` where neither is to be had.
pub fn today() -> Option<Date> {
    if let Some(date) = std::env::var("AURSAVR_DATE").ok().and_then(|v| parse_date(&v)) {
        return Some(date);
    }
    local_date()
}

fn local_date() -> Option<Date> {
    local_year_and_date().map(|(_, date)| date)
}

#[cfg(windows)]
fn local_year_and_date() -> Option<(i32, Date)> {
    // SAFETY: GetLocalTime takes no input and only fills in the struct that
    // the binding owns and returns.
    let now = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let date = Date { month: u8::try_from(now.wMonth).ok()?, day: u8::try_from(now.wDay).ok()? };
    Some((i32::from(now.wYear), date))
}

#[cfg(not(windows))]
fn local_year_and_date() -> Option<(i32, Date)> {
    None
}

/// A moon phase written as a number from 0 to 1, or `None` if it is not one.
pub fn parse_moon(s: &str) -> Option<f32> {
    let phase: f32 = s.trim().parse().ok()?;
    (0.0..=1.0).contains(&phase).then_some(if phase >= 1.0 { 0.0 } else { phase })
}

/// The moon's phase today (0 new, 0.5 full): `AURSAVR_MOON` (0 to 1) if it
/// names one; else the phase on `AURSAVR_DATE` (`MM-DD`, in this year) if it
/// names a date; else the phase on the local date. `None` where none is to
/// be had.
pub fn today_moon() -> Option<f32> {
    if let Some(phase) = std::env::var("AURSAVR_MOON").ok().and_then(|v| parse_moon(&v)) {
        return Some(phase);
    }
    let (year, local) = local_year_and_date()?;
    let date = std::env::var("AURSAVR_DATE").ok().and_then(|v| parse_date(&v)).unwrap_or(local);
    Some(crate::moon::phase(year, date.month, date.day))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(month: u8, day: u8) -> Occasion {
        occasion(Date { month, day })
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-5
    }

    #[test]
    fn geese_fly_in_spring_and_autumn_and_not_in_between() {
        for (m, d) in [(1, 15), (2, 10), (6, 15), (7, 20), (8, 1), (12, 25), (3, 14), (4, 27)] {
            assert_eq!(on(m, d).geese_per_hour, 0.0, "{m}-{d}");
        }
        // The peaks, with the autumn one a little weaker than the spring's.
        assert!(close(on(4, 5).geese_per_hour, 6.0), "{}", on(4, 5).geese_per_hour);
        assert!(close(on(10, 10).geese_per_hour, 5.0), "{}", on(10, 10).geese_per_hour);
        // Building and dying away over three weeks, a little each day.
        let mut last = 0.0;
        for day in 15..=31 {
            let now = on(3, day).geese_per_hour;
            assert!(now >= last, "3-{day}: {now} after {last}");
            last = now;
        }
        for day in 1..=5 {
            let now = on(4, day).geese_per_hour;
            assert!(now >= last, "4-{day}: {now} after {last}");
            last = now;
        }
        for day in 6..=26 {
            let now = on(4, day).geese_per_hour;
            assert!(now <= last, "4-{day}: {now} after {last}");
            last = now;
        }
        assert!(on(9, 25).geese_per_hour > 0.0 && on(10, 30).geese_per_hour > 0.0);
    }

    #[test]
    fn loons_are_on_the_lakes_from_spring_to_autumn() {
        for (m, d) in [(1, 15), (2, 10), (3, 30), (4, 20), (11, 1), (11, 30), (12, 25)] {
            assert_eq!(on(m, d).loons_per_hour, 0.0, "{m}-{d}");
        }
        for (m, d) in [(5, 25), (6, 15), (7, 20), (8, 31), (9, 14)] {
            assert!(close(on(m, d).loons_per_hour, 1.5), "{m}-{d}: {}", on(m, d).loons_per_hour);
        }
        // They arrive over a few weeks after the ice goes out, and leave over
        // a few before it comes back.
        let mut last = 0.0;
        for (m, d) in (21..=30).map(|d| (4, d)).chain((1..=20).map(|d| (5, d))) {
            let now = on(m, d).loons_per_hour;
            assert!(now >= last, "{m}-{d}: {now} after {last}");
            last = now;
        }
        assert!(on(5, 5).loons_per_hour > 0.0 && on(5, 5).loons_per_hour < 1.5);
        for (m, d) in (15..=30).map(|d| (9, d)).chain((1..=25).map(|d| (10, d))) {
            let now = on(m, d).loons_per_hour;
            assert!(now <= last, "{m}-{d}: {now} after {last}");
            last = now;
        }
        assert!(on(10, 5).loons_per_hour > 0.0 && on(10, 5).loons_per_hour < 1.5);
    }

    #[test]
    fn a_forced_moon_phase_is_a_number_from_zero_to_one() {
        assert_eq!(parse_moon("0.5"), Some(0.5));
        assert_eq!(parse_moon(" 0 "), Some(0.0));
        assert_eq!(parse_moon("1"), Some(0.0), "a full cycle is a new moon");
        for bad in ["", "full", "-0.1", "1.5", "NaN", "inf"] {
            assert_eq!(parse_moon(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn every_boundary_in_the_window_calendar() {
        let cases = [
            ((11, 30), 0.0),
            ((12, 1), 0.5),
            ((12, 12), 0.5),
            ((12, 13), 1.0),
            ((12, 31), 1.0),
            ((1, 1), 1.0),
            ((1, 5), 1.0),
            ((1, 6), 0.7),
            ((2, 28), 0.7),
            ((2, 29), 0.7),
            ((3, 1), 0.0),
            ((7, 15), 0.0),
        ];
        for ((m, d), want) in cases {
            assert!(close(on(m, d).window, want), "{m}-{d}: {}", on(m, d).window);
        }
    }

    #[test]
    fn lights_rise_nightly_then_fade_slowly_to_none_by_mid_january() {
        assert_eq!(on(12, 12).lights, 0.0);
        for day in 13..=24 {
            assert!(close(on(12, day).lights, f32::from(day - 12) / 13.0), "12-{day}");
        }
        assert_eq!((on(12, 25).lights, on(12, 26).lights), (1.0, 1.0));
        assert!(close(on(12, 27).lights, 0.96));
        assert!(close(on(12, 31).lights, 0.8));
        // Then a little less each night, the last of them on the 17th.
        for day in 1..=17 {
            assert!(close(on(1, day).lights, 0.8 * (1.0 - f32::from(day) / 18.0)), "1-{day}");
        }
        assert!(on(1, 17).lights > 0.0 && on(1, 15).lights > on(1, 16).lights);
        assert_eq!(on(1, 18).lights, 0.0);
        assert_eq!(on(6, 24).lights, 0.0);
    }

    #[test]
    fn the_star_of_bethlehem_rises_on_christmas_eve_and_is_brightest_on_epiphany() {
        let star = |m, d| on(m, d).bethlehem;
        assert_eq!((star(12, 23), star(1, 7), star(2, 1), star(7, 4)), (0.0, 0.0, 0.0, 0.0));
        assert!(star(12, 24) > 0.0 && star(12, 24) < star(12, 25));
        assert!(star(12, 25) <= star(1, 1) && star(1, 1) <= star(1, 5) && star(1, 5) < star(1, 6));
        assert_eq!(star(1, 6), 1.0);
        for day in 24..=31 {
            assert!(star(12, day) > 0.0, "12-{day}");
        }
    }

    #[test]
    fn the_sleigh_builds_to_christmas_eve_and_keeps_flying_through_new_year_to_twelfth_night() {
        let rate = |m, d| on(m, d).sleigh_per_hour;
        assert_eq!((rate(12, 21), rate(1, 7), rate(2, 1), rate(7, 4)), (0.0, 0.0, 0.0, 0.0));
        assert!(rate(12, 22) > 0.0 && rate(12, 22) < rate(12, 23) && rate(12, 23) < rate(12, 24));
        assert!(rate(12, 24) >= 12.0, "about every five minutes on the Eve");
        assert!(rate(12, 25) > 0.0 && rate(12, 25) < rate(12, 24), "less often on the day");
        // Every day from the 22nd to Twelfth Night has some.
        for day in 22..=31 {
            assert!(rate(12, day) > 0.0, "12-{day}");
        }
        for day in 1..=6 {
            assert!(rate(1, day) > 0.0, "1-{day}");
        }
        // The New Year's celebrations are busier than the days around them.
        assert!(rate(12, 31) > rate(12, 30) && rate(1, 1) > rate(1, 2));
        assert_eq!(rate(12, 31), rate(1, 1));
    }

    #[test]
    fn the_village_comes_out_on_the_20th_and_fades_away_slowly_by_the_19th_of_january() {
        let village = |m, d| on(m, d).village;
        assert_eq!((village(12, 19), village(12, 1), village(7, 4)), (0.0, 0.0, 0.0));
        // Brighter each night to Christmas.
        for (day, want) in [(20, 0.2), (21, 0.36), (22, 0.52), (23, 0.68), (24, 0.84), (25, 1.0)] {
            assert!(close(village(12, day), want), "12-{day}: {}", village(12, day));
        }
        assert_eq!((village(12, 28), village(12, 31)), (1.0, 1.0));
        // Then a little less each night, still there past the middle of January.
        for day in 1..=18 {
            assert!(close(village(1, day), 1.0 - f32::from(day) / 19.0), "1-{day}");
        }
        assert!(village(1, 15) > 0.2 && village(1, 18) > 0.0);
        assert_eq!((village(1, 19), village(2, 1)), (0.0, 0.0));
    }

    #[test]
    fn showers_build_and_wrap_the_year() {
        // Perseids: a quarter of the way up with three days to go.
        let rate = |m, d| on(m, d).meteors_per_minute;
        assert!(close(rate(8, 8), 0.2));
        assert!(close(rate(8, 9), 0.2 + 1.05 * 0.25));
        assert!(close(rate(8, 11), 0.2 + 1.05 * 0.75));
        assert!(close(rate(8, 12), 1.25));
        assert!(close(rate(8, 16), 0.2));
        // Quadrantids (3 January) are already building on New Year's Eve, which
        // gets nothing extra of its own: the fireworks mark that.
        assert!(close(rate(12, 31), 0.2 + 0.8 * 0.25));
        assert!(close(rate(12, 29), 0.2));
        assert!(close(rate(1, 1), 0.2 + 0.8 * 0.5), "{}", rate(1, 1));
        assert!(close(rate(1, 3), 1.0));
    }

    #[test]
    fn quiet_days_have_the_base_rate() {
        for (m, d) in [(3, 15), (6, 20), (9, 10)] {
            assert!(close(on(m, d).meteors_per_minute, 0.2), "{m}-{d}");
        }
    }

    #[test]
    fn fireworks_build_to_new_year_and_die_away() {
        let at = |m, d| {
            let o = on(m, d);
            (o.fireworks_per_minute, o.burst_radius)
        };
        for (m, d) in [(3, 15), (7, 4), (12, 20), (1, 12)] {
            assert_eq!(at(m, d), (0.0, 0.0), "{m}-{d}");
        }
        assert_eq!(at(12, 21), (0.125, 0.045));
        assert_eq!(at(12, 26), (1.0, 0.052));
        assert_eq!(at(12, 30), (2.0, 0.063));
        assert_eq!(at(12, 31), (12.0, 0.111));
        // The way down mirrors the way up.
        assert_eq!(at(1, 1), at(12, 31));
        for day in 21..=30 {
            assert_eq!(at(12, day), at(1, 32 - day), "12-{day}");
        }
        // Every day is busier and bigger than the one before it.
        for day in 22..=31 {
            let (a, b) = (at(12, day - 1), at(12, day));
            assert!(b.0 > a.0 && b.1 > a.1, "12-{day}");
        }
    }

    #[test]
    fn snow_builds_through_december_and_thins_through_february() {
        let snow = |m, d| on(m, d).snow;
        for (m, d) in [(3, 1), (7, 15), (11, 30)] {
            assert_eq!(snow(m, d), 0.0, "{m}-{d}");
        }
        assert!(close(snow(12, 1), 0.25), "a dusting: {}", snow(12, 1));
        assert!((0.7..0.8).contains(&snow(12, 16)), "{}", snow(12, 16));
        for (m, d) in [(12, 24), (12, 31), (1, 1), (1, 31)] {
            assert_eq!(snow(m, d), 1.0, "{m}-{d}");
        }
        for day in 2..=24 {
            assert!(snow(12, day) > snow(12, day - 1), "12-{day}");
        }
        for day in 2..=29 {
            assert!(snow(2, day) < snow(2, day - 1), "2-{day}");
        }
        assert!(snow(2, 1) > 0.9 && snow(2, 29) > 0.0 && snow(2, 29) < 0.1);
    }

    #[test]
    fn fireflies_come_in_june_and_are_gone_by_september() {
        let out = |m, d| on(m, d).fireflies;
        for (m, d) in [(1, 1), (5, 31), (9, 1), (10, 15), (12, 25)] {
            assert_eq!(out(m, d), 0.0, "{m}-{d}");
        }
        assert!(close(out(6, 1), 0.2), "a few: {}", out(6, 1));
        for (m, d) in [(6, 21), (6, 30), (7, 1), (7, 31)] {
            assert_eq!(out(m, d), 1.0, "{m}-{d}");
        }
        for day in 2..=21 {
            assert!(out(6, day) > out(6, day - 1), "6-{day}");
        }
        for day in 2..=31 {
            assert!(out(8, day) < out(8, day - 1), "8-{day}");
        }
        assert!(out(8, 1) > 0.9 && out(8, 31) > 0.0 && out(8, 31) < 0.1);
    }

    #[test]
    fn halloween_builds_to_the_31st_and_is_gone_on_7_november() {
        let spooky = |m, d| on(m, d).halloween;
        for (m, d) in [(10, 1), (10, 16), (11, 7), (11, 30), (12, 25), (6, 15)] {
            assert_eq!(spooky(m, d), 0.0, "{m}-{d}");
        }
        // The shader lights one pumpkin in seven for each seventh begun.
        let pumpkins = |m, d| (spooky(m, d) * 7.0 - 0.001).ceil() as u8;
        let nights: Vec<u8> = (17..=31).map(|d| pumpkins(10, d)).collect();
        assert_eq!(nights, [1, 1, 2, 2, 3, 3, 3, 4, 4, 5, 5, 6, 6, 6, 7]);
        let after: Vec<u8> = (1..=7).map(|d| pumpkins(11, d)).collect();
        assert_eq!(after, [6, 5, 4, 3, 2, 1, 0]);
        assert_eq!(spooky(10, 31), 1.0);
        for day in 18..=31 {
            assert!(spooky(10, day) > spooky(10, day - 1), "10-{day}");
        }
        assert!(spooky(11, 1) < 1.0);
        for day in 2..=6 {
            assert!(spooky(11, day) < spooky(11, day - 1), "11-{day}");
        }
        assert!(spooky(11, 6) > 0.0);
    }

    #[test]
    fn the_cabin_comes_out_for_halloween() {
        for (m, d) in [(10, 17), (10, 31), (11, 6)] {
            assert!(on(m, d).window > 0.5, "{m}-{d}");
        }
        for (m, d) in [(10, 16), (11, 7), (11, 30)] {
            assert_eq!(on(m, d).window, 0.0, "{m}-{d}");
        }
    }

    #[test]
    fn parse_date_takes_only_real_dates() {
        assert_eq!(parse_date("12-25"), Some(Date { month: 12, day: 25 }));
        assert_eq!(parse_date(" 02-29 "), Some(Date { month: 2, day: 29 }));
        assert_eq!(parse_date("1-5"), Some(Date { month: 1, day: 5 }));
        for bad in ["13-01", "00-10", "02-30", "04-31", "12-00", "dec", "", "12", "12-25-1", "-1-5"] {
            assert_eq!(parse_date(bad), None, "{bad:?}");
        }
    }
}
