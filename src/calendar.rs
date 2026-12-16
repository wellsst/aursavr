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
    /// Shooting stars per minute, on average, on each screen.
    pub meteors_per_minute: f32,
}

impl Occasion {
    /// Nothing at all.
    pub const NONE: Occasion = Occasion { window: 0.0, lights: 0.0, meteors_per_minute: 0.0 };
}

/// Month lengths, February with its leap day.
const MONTH_DAYS: [u8; 12] = [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
const YEAR_DAYS: u16 = 366;

/// Shooting stars per minute on an ordinary night.
const BASE_RATE: f32 = 0.2;
/// ... and at New Year's Eve, built up to from the 27th of December.
const NEW_YEAR_RATE: f32 = 1.5;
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

/// The occasion on `date`.
pub fn occasion(date: Date) -> Occasion {
    Occasion {
        window: window(date),
        lights: lights(date),
        meteors_per_minute: meteor_rate(date),
    }
}

/// Dim through early December, lit from the twelve nights before Christmas
/// to Twelfth Night, and a little lower for the rest of the winter.
fn window(date: Date) -> f32 {
    match (date.month, date.day) {
        (12, 1..=12) => 0.5,
        (12, _) | (1, 1..=5) => 1.0,
        (1, _) | (2, _) => 0.7,
        _ => 0.0,
    }
}

/// Twelve nights of more lights up to Christmas, a little thinner towards
/// New Year, then going out to the last on 5 January.
fn lights(date: Date) -> f32 {
    match (date.month, date.day) {
        (12, d @ 13..=24) => f32::from(d - 12) / 13.0,
        (12, 25 | 26) => 1.0,
        (12, d @ 27..=31) => 1.0 - 0.04 * f32::from(d - 26),
        (1, d @ 1..=5) => [0.65, 0.5, 0.35, 0.2, 0.08][usize::from(d - 1)],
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
    if let (12, d @ 27..=31) = (date.month, date.day) {
        rate = rate.max(BASE_RATE + (NEW_YEAR_RATE - BASE_RATE) * f32::from(d - 26) / 5.0);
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

#[cfg(windows)]
fn local_date() -> Option<Date> {
    // SAFETY: GetLocalTime takes no input and only fills in the struct that
    // the binding owns and returns.
    let now = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    Some(Date { month: u8::try_from(now.wMonth).ok()?, day: u8::try_from(now.wDay).ok()? })
}

#[cfg(not(windows))]
fn local_date() -> Option<Date> {
    None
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
    fn lights_rise_nightly_then_fall_to_none() {
        assert_eq!(on(12, 12).lights, 0.0);
        for day in 13..=24 {
            assert!(close(on(12, day).lights, f32::from(day - 12) / 13.0), "12-{day}");
        }
        assert_eq!((on(12, 25).lights, on(12, 26).lights), (1.0, 1.0));
        assert!(close(on(12, 27).lights, 0.96));
        assert!(close(on(12, 31).lights, 0.8));
        for (day, want) in [(1, 0.65), (2, 0.5), (3, 0.35), (4, 0.2), (5, 0.08), (6, 0.0)] {
            assert!(close(on(1, day).lights, want), "1-{day}: {}", on(1, day).lights);
        }
        assert_eq!(on(6, 24).lights, 0.0);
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
        // Quadrantids (3 January) are already building on New Year's Eve, but
        // New Year's Eve itself is busier.
        assert!(close(rate(12, 31), 1.5));
        assert!(rate(12, 27) < rate(12, 29) && rate(12, 29) < rate(12, 31));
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
    fn parse_date_takes_only_real_dates() {
        assert_eq!(parse_date("12-25"), Some(Date { month: 12, day: 25 }));
        assert_eq!(parse_date(" 02-29 "), Some(Date { month: 2, day: 29 }));
        assert_eq!(parse_date("1-5"), Some(Date { month: 1, day: 5 }));
        for bad in ["13-01", "00-10", "02-30", "04-31", "12-00", "dec", "", "12", "12-25-1", "-1-5"] {
            assert_eq!(parse_date(bad), None, "{bad:?}");
        }
    }
}
