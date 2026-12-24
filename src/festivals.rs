//! The year's festivals: for a date, what the cabin, its lights, its window
//! and the sky do to mark it. Pure functions of the date; nothing here draws.
//!
//! Most festivals have a fixed day. Some move: Easter by arithmetic, the
//! Thanksgivings and Mother's Day by the weekday, and the lunar and
//! lunisolar ones (Lunar New Year, Diwali, Hanukkah, Ramadan, Eid, Holi,
//! Mid-Autumn) from the tables below, which end in 2035. Past the end of a
//! table that festival is simply not shown.
//!
//! A day can hold several festivals; their [`Look`]s are merged field by
//! field, the earlier one in [`RULES`] winning where both have a say.

use crate::calendar::Date;

/// The colours the cabin's fairy lights take. `Classic` is the usual
/// red, green, blue and amber.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Palette {
    #[default]
    Classic,
    Pink,
    Green,
    Tricolour,
    RedWhite,
    Pastel,
    Orange,
    Gold,
    Red,
    Blue,
    Rainbow,
    Purple,
}

impl Palette {
    /// Its number in the shader's table (`Classic` is 0).
    pub fn id(self) -> f32 {
        self as u8 as f32
    }
}

/// A small picture shown in the cabin's window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Motif {
    #[default]
    None,
    Heart,
    Shamrock,
    Egg,
    /// Nine flames in a row, `count` of them lit (the helper and the number
    /// of nights so far).
    Menorah,
    /// Seven candles, `count` lit.
    Kinara,
    /// Up to four candles, `count` lit (Advent, the Day of the Dead).
    Candles,
    Crescent,
    Poppy,
    Pi,
    Lantern,
    Diya,
    Flower,
    Maple,
    Globe,
    Star,
}

impl Motif {
    /// Its number in the shader (`None` is 0).
    pub fn id(self) -> f32 {
        self as u8 as f32
    }
}

/// What drifts through the sky or the yard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriftShape {
    Heart,
    Shamrock,
    Petal,
    Leaf,
    Maple,
    Lantern,
    Confetti,
    Ember,
}

/// A slow drift of small shapes, falling or rising.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drift {
    pub shape: DriftShape,
    /// How many, 0 to 1 of the most there are.
    pub amount: f32,
    /// Their colour, linear; `None` for a mix of festive colours.
    pub colour: Option<[f32; 3]>,
    /// Rising (hearts, lanterns, embers) rather than falling.
    pub rising: bool,
}

/// The colours a festival's fireworks take.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FireworkPalette {
    #[default]
    Mixed,
    Tricolour,
    RedWhite,
    Gold,
    RedGold,
}

impl DriftShape {
    /// Its number in the shader, from 1 (0 is "nothing").
    pub fn id(self) -> f32 {
        1.0 + self as u8 as f32
    }
}

impl FireworkPalette {
    /// The colours a burst picks from, linear.
    pub fn colours(self) -> &'static [[f32; 3]] {
        const MIXED: [[f32; 3]; 6] = [
            [1.0, 0.62, 0.18],
            [1.0, 0.18, 0.12],
            [0.22, 1.0, 0.38],
            [0.28, 0.48, 1.0],
            [0.68, 0.3, 1.0],
            [0.85, 0.9, 1.0],
        ];
        const TRICOLOUR: [[f32; 3]; 3] = [[1.0, 0.16, 0.14], [0.9, 0.93, 1.0], [0.25, 0.42, 1.0]];
        const RED_WHITE: [[f32; 3]; 2] = [[1.0, 0.14, 0.12], [0.92, 0.94, 1.0]];
        const GOLD: [[f32; 3]; 4] = [[1.0, 0.62, 0.16], [1.0, 0.8, 0.35], [1.0, 0.42, 0.1], [1.0, 0.92, 0.7]];
        const RED_GOLD: [[f32; 3]; 3] = [[1.0, 0.16, 0.1], [1.0, 0.7, 0.2], [1.0, 0.45, 0.12]];
        match self {
            FireworkPalette::Mixed => &MIXED,
            FireworkPalette::Tricolour => &TRICOLOUR,
            FireworkPalette::RedWhite => &RED_WHITE,
            FireworkPalette::Gold => &GOLD,
            FireworkPalette::RedGold => &RED_GOLD,
        }
    }
}

/// A festival's fireworks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fireworks {
    pub per_minute: f32,
    pub radius: f32,
    pub palette: FireworkPalette,
}

/// What a day's festival asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Its name, for tests and the log.
    pub name: &'static str,
    /// The cabin's window, 0 (no cabin) to 1.
    pub window: f32,
    /// The share of the fairy lights lit.
    pub lights: f32,
    pub palette: Palette,
    pub motif: Motif,
    /// How many candles of the motif are lit.
    pub count: u8,
    pub drift: Option<Drift>,
    pub fireworks: Option<Fireworks>,
    /// A beast that calls round on the day, and how often an hour.
    pub guest: Option<Guest>,
}

/// A festival's guest on the ground: Easter's rabbit, Thanksgiving's turkey.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guest {
    pub beast: crate::wildlife::Beast,
    pub per_hour: f32,
}

impl Look {
    pub const NONE: Look = Look {
        name: "",
        window: 0.0,
        lights: 0.0,
        palette: Palette::Classic,
        motif: Motif::None,
        count: 0,
        drift: None,
        fireworks: None,
        guest: None,
    };

    /// `self` with what it leaves unsaid taken from `other`.
    fn or(self, other: Look) -> Look {
        let (motif, count) = if self.motif == Motif::None { (other.motif, other.count) } else { (self.motif, self.count) };
        Look {
            name: if self.name.is_empty() { other.name } else { self.name },
            window: self.window.max(other.window),
            lights: self.lights.max(other.lights),
            palette: if self.palette == Palette::Classic { other.palette } else { self.palette },
            motif,
            count,
            drift: self.drift.or(other.drift),
            fireworks: self.fireworks.or(other.fireworks),
            guest: self.guest.or(other.guest),
        }
    }
}

// ---- dates ------------------------------------------------------------

/// Days since 1970-01-01 (the standard civil-date arithmetic).
pub fn days(year: i32, month: u8, day: u8) -> i64 {
    let y = i64::from(year) - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The date `days` days after 1970-01-01.
pub fn from_days(z: i64) -> Date {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    let year = (yoe + era * 400 + i64::from(month <= 2)) as i32;
    Date { year, month, day }
}

/// How many days `date` is after the Mid-Autumn Festival, if one is near.
pub fn days_from_mid_autumn(date: Date) -> Option<i64> {
    from_table(date, &MID_AUTUMN)
}

fn day_number(date: Date) -> i64 {
    days(date.year, date.month, date.day)
}

/// 0 for Monday to 6 for Sunday.
pub fn weekday(date: Date) -> u8 {
    // 1970-01-01 was a Thursday.
    (day_number(date) + 3).rem_euclid(7) as u8
}

/// Easter Sunday in `year` (the Gregorian computus).
pub fn easter(year: i32) -> Date {
    let a = year % 19;
    let b = year / 100;
    let c = year % 100;
    let d = b / 4;
    let e = b % 4;
    let f = (b + 8) / 25;
    let g = (b - f + 1) / 3;
    let h = (19 * a + b - d - g + 15) % 30;
    let i = c / 4;
    let k = c % 4;
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let month = (h + l - 7 * m + 114) / 31;
    let day = (h + l - 7 * m + 114) % 31 + 1;
    Date { year, month: month as u8, day: day as u8 }
}

/// The `n`th (1 to 4) `weekday` (0 Monday to 6 Sunday) of a month.
pub fn nth_weekday(year: i32, month: u8, weekday_wanted: u8, n: u8) -> Date {
    let first = Date { year, month, day: 1 };
    let ahead = (i16::from(weekday_wanted) - i16::from(weekday(first))).rem_euclid(7) as u8;
    Date { year, month, day: 1 + ahead + 7 * (n - 1) }
}

/// How many days `date` is after `feast` (negative before it).
fn offset(date: Date, feast: Date) -> i64 {
    day_number(date) - day_number(feast)
}

/// How many days `date` is after the same-named day of `feast`'s table in
/// the nearest year (the festival that falls closest to `date`), if any.
fn from_table(date: Date, table: &[(i32, u8, u8)]) -> Option<i64> {
    table
        .iter()
        .map(|&(year, month, day)| offset(date, Date { year, month, day }))
        .min_by_key(|off| off.abs())
        .filter(|off| off.abs() < 40)
}

/// Strength in (0, 1] on a day `off` from a feast: building from `before`
/// days ahead to 1 on the day and thinning over `after` days. 0 outside.
fn around(off: i64, before: i64, after: i64) -> f32 {
    if off < -before || off > after {
        0.0
    } else if off <= 0 {
        (off + before + 1) as f32 / (before + 1) as f32
    } else {
        1.0 - off as f32 / (after + 1) as f32
    }
}

fn fixed(date: Date, month: u8, day: u8, before: i64, after: i64) -> f32 {
    around(offset(date, Date { year: date.year, month, day }), before, after)
}

// ---- the lights' and fireworks' colours -----------------------------------

const PINK: [f32; 3] = [1.0, 0.35, 0.55];
const SHAMROCK: [f32; 3] = [0.2, 0.9, 0.35];
const PETAL: [f32; 3] = [1.0, 0.72, 0.8];
const AMBER_LEAF: [f32; 3] = [0.95, 0.5, 0.12];
const MAPLE_RED: [f32; 3] = [0.95, 0.15, 0.1];
const LANTERN_RED: [f32; 3] = [1.0, 0.2, 0.1];
const LANTERN_GOLD: [f32; 3] = [1.0, 0.68, 0.25];
const EMBER: [f32; 3] = [1.0, 0.45, 0.1];

fn look(name: &'static str) -> Look {
    Look { name, ..Look::NONE }
}

// ---- the tables -------------------------------------------------------------

// Checked 2026-12-25 against timeanddate.com (per-country year pages), the
// Hong Kong Observatory's lunar table, Hebcal, Drik Panchang and AstroSage.
// The Islamic dates are the calculated ones (Saudi Arabia's, tentative); the
// moon sighted locally can move them by a day.

/// (year, month, day) of Lunar New Year's Day.
const LUNAR_NEW_YEAR: [(i32, u8, u8); 10] = [
    (2026, 2, 17), (2027, 2, 6), (2028, 1, 26), (2029, 2, 13), (2030, 2, 3),
    (2031, 1, 23), (2032, 2, 11), (2033, 1, 31), (2034, 2, 19), (2035, 2, 8),
];
/// Diwali's main day (Lakshmi Puja).
const DIWALI: [(i32, u8, u8); 10] = [
    (2026, 11, 8), (2027, 10, 29), (2028, 10, 17), (2029, 11, 5), (2030, 10, 26),
    (2031, 11, 14), (2032, 11, 2), (2033, 10, 22), (2034, 11, 10), (2035, 10, 30),
];
/// The evening Hanukkah begins (its first candle); it ends eight days later.
const HANUKKAH: [(i32, u8, u8); 10] = [
    (2026, 12, 4), (2027, 12, 24), (2028, 12, 12), (2029, 12, 1), (2030, 12, 20),
    (2031, 12, 9), (2032, 11, 27), (2033, 12, 16), (2034, 12, 6), (2035, 12, 25),
];
/// The main day of Holi.
const HOLI: [(i32, u8, u8); 10] = [
    (2026, 3, 4), (2027, 3, 22), (2028, 3, 11), (2029, 3, 1), (2030, 3, 20),
    (2031, 3, 9), (2032, 3, 27), (2033, 3, 16), (2034, 3, 5), (2035, 3, 24),
];
/// The first day of Ramadan (2030 has two).
const RAMADAN: [(i32, u8, u8); 11] = [
    (2026, 2, 18), (2027, 2, 8), (2028, 1, 28), (2029, 1, 16), (2030, 1, 6), (2030, 12, 26),
    (2031, 12, 15), (2032, 12, 4), (2033, 11, 23), (2034, 11, 12), (2035, 11, 2),
];
/// Eid al-Fitr, the end of Ramadan (2033 has two).
const EID_AL_FITR: [(i32, u8, u8); 11] = [
    (2026, 3, 20), (2027, 3, 10), (2028, 2, 27), (2029, 2, 15), (2030, 2, 5), (2031, 1, 25),
    (2032, 1, 14), (2033, 1, 3), (2033, 12, 23), (2034, 12, 12), (2035, 12, 2),
];
/// Eid al-Adha.
const EID_AL_ADHA: [(i32, u8, u8); 10] = [
    (2026, 5, 27), (2027, 5, 16), (2028, 5, 5), (2029, 4, 24), (2030, 4, 13),
    (2031, 4, 2), (2032, 3, 22), (2033, 3, 11), (2034, 3, 1), (2035, 2, 18),
];
/// The Mid-Autumn Festival.
const MID_AUTUMN: [(i32, u8, u8); 10] = [
    (2026, 9, 25), (2027, 9, 15), (2028, 10, 3), (2029, 9, 22), (2030, 9, 12),
    (2031, 10, 1), (2032, 9, 19), (2033, 9, 8), (2034, 9, 27), (2035, 9, 16),
];

// ---- the rules ----------------------------------------------------------------

type Rule = fn(Date) -> Option<Look>;

/// In order of say: where two festivals want the same thing, the earlier wins.
const RULES: &[Rule] = &[
    // The short ones first, so a day's own festival is not lost under a
    // month-long one.
    hanukkah,
    kwanzaa,
    diwali,
    eid,
    holi,
    mardi_gras,
    easter_week,
    valentine,
    st_patrick,
    pi_day,
    earth_day,
    mothers_day,
    midsummer,
    canada_day,
    independence_day,
    bastille_day,
    mid_autumn,
    thanksgiving,
    day_of_the_dead,
    bonfire_night,
    lunar_new_year,
    remembrance,
    ramadan,
    pride,
    advent,
    blossom,
    autumn_leaves,
];

/// The festival look of `date`: everything that falls on it, merged.
pub fn festival(date: Date) -> Look {
    RULES.iter().filter_map(|rule| rule(date)).fold(Look::NONE, |sum, next| sum.or(next))
}

fn hanukkah(date: Date) -> Option<Look> {
    // Eight nights from the first evening: night n shows n candles and the
    // helper, lit from the evening before the day.
    let off = from_table(date, &HANUKKAH)?;
    if !(0..=7).contains(&off) {
        return None;
    }
    let christmas_near = date.month == 12 && date.day >= 24 || date.month == 1;
    Some(Look {
        window: 1.0,
        lights: if christmas_near { 0.0 } else { 0.8 },
        palette: if christmas_near { Palette::Classic } else { Palette::Blue },
        motif: Motif::Menorah,
        count: (off + 1) as u8,
        ..look("hanukkah")
    })
}

fn kwanzaa(date: Date) -> Option<Look> {
    let off = offset(date, Date { year: date.year, month: 12, day: 26 });
    let off = if date.month == 1 { offset(date, Date { year: date.year - 1, month: 12, day: 26 }) } else { off };
    if !(0..=6).contains(&off) {
        return None;
    }
    Some(Look { window: 1.0, motif: Motif::Kinara, count: (off + 1) as u8, ..look("kwanzaa") })
}

fn diwali(date: Date) -> Option<Look> {
    let off = from_table(date, &DIWALI)?;
    let s = around(off, 2, 2);
    (s > 0.0).then(|| Look {
        window: 1.0,
        lights: 0.6 + 0.4 * s,
        palette: Palette::Gold,
        motif: Motif::Diya,
        fireworks: Some(Fireworks { per_minute: 5.0 * s * s, radius: 0.07, palette: FireworkPalette::Gold }),
        drift: Some(Drift { shape: DriftShape::Lantern, amount: 0.3 + 0.7 * s, colour: Some(LANTERN_GOLD), rising: true }),
        ..look("diwali")
    })
}

fn lunar_new_year(date: Date) -> Option<Look> {
    // Out from the eve to the Lantern Festival, fifteen days on.
    let off = from_table(date, &LUNAR_NEW_YEAR)?;
    if !(-1..=14).contains(&off) {
        return None;
    }
    let peak = if off <= 1 { 1.0 } else if off >= 13 { 1.0 } else { 0.35 };
    Some(Look {
        window: 1.0,
        lights: 0.7 + 0.3 * peak,
        palette: Palette::Red,
        motif: Motif::Lantern,
        fireworks: Some(Fireworks { per_minute: 5.0 * peak * peak, radius: 0.075, palette: FireworkPalette::RedGold }),
        drift: Some(Drift { shape: DriftShape::Lantern, amount: 0.25 + 0.75 * peak, colour: Some(LANTERN_RED), rising: true }),
        ..look("lunar new year")
    })
}

fn holi(date: Date) -> Option<Look> {
    let off = from_table(date, &HOLI)?;
    let s = around(off, 1, 1);
    (s > 0.0).then(|| Look {
        window: 0.8,
        lights: 0.8 * s,
        palette: Palette::Rainbow,
        drift: Some(Drift { shape: DriftShape::Confetti, amount: 0.4 + 0.6 * s, colour: None, rising: true }),
        ..look("holi")
    })
}

fn ramadan(date: Date) -> Option<Look> {
    let off = from_table(date, &RAMADAN)?;
    (0..=28).contains(&off).then(|| Look { window: 0.6, motif: Motif::Crescent, ..look("ramadan") })
}

fn eid(date: Date) -> Option<Look> {
    let fitr = from_table(date, &EID_AL_FITR).filter(|o| (0..=2).contains(o));
    let adha = from_table(date, &EID_AL_ADHA).filter(|o| (0..=2).contains(o));
    let off = fitr.or(adha)?;
    let s = around(off, 0, 2);
    Some(Look {
        window: 1.0,
        lights: 0.6,
        palette: Palette::Gold,
        motif: Motif::Crescent,
        fireworks: Some(Fireworks { per_minute: 2.0 * s, radius: 0.06, palette: FireworkPalette::Gold }),
        drift: Some(Drift { shape: DriftShape::Lantern, amount: 0.3 + 0.4 * s, colour: Some(LANTERN_GOLD), rising: true }),
        ..look("eid")
    })
}

fn mardi_gras(date: Date) -> Option<Look> {
    let fat_tuesday = from_days(day_number(easter(date.year)) - 47);
    let s = around(offset(date, fat_tuesday), 2, 0);
    (s > 0.0).then(|| Look {
        window: 0.9,
        lights: 0.5 + 0.5 * s,
        palette: Palette::Purple,
        drift: Some(Drift { shape: DriftShape::Confetti, amount: 0.25 + 0.75 * s, colour: None, rising: false }),
        ..look("mardi gras")
    })
}

fn easter_week(date: Date) -> Option<Look> {
    let off = offset(date, easter(date.year));
    // Maundy Thursday to Easter Monday.
    if !(-3..=1).contains(&off) {
        return None;
    }
    Some(Look {
        window: 0.9,
        lights: if off >= -2 { 0.8 } else { 0.4 },
        palette: Palette::Pastel,
        motif: Motif::Egg,
        guest: Some(Guest { beast: crate::wildlife::Beast::Rabbit, per_hour: 12.0 }),
        ..look("easter")
    })
}

fn valentine(date: Date) -> Option<Look> {
    let s = fixed(date, 2, 14, 4, 0);
    (s > 0.0).then(|| Look {
        window: 0.9,
        lights: 0.4 + 0.6 * s,
        palette: Palette::Pink,
        motif: Motif::Heart,
        drift: Some(Drift { shape: DriftShape::Heart, amount: 0.15 + 0.85 * s, colour: Some(PINK), rising: true }),
        ..look("valentine")
    })
}

fn st_patrick(date: Date) -> Option<Look> {
    let s = fixed(date, 3, 17, 2, 0);
    (s > 0.0).then(|| Look {
        window: 0.9,
        lights: 0.5 + 0.5 * s,
        palette: Palette::Green,
        motif: Motif::Shamrock,
        drift: Some(Drift { shape: DriftShape::Shamrock, amount: 0.2 + 0.8 * s, colour: Some(SHAMROCK), rising: false }),
        ..look("st patrick")
    })
}

fn pi_day(date: Date) -> Option<Look> {
    (date.month == 3 && date.day == 14).then(|| Look { window: 0.7, motif: Motif::Pi, ..look("pi day") })
}

fn earth_day(date: Date) -> Option<Look> {
    (date.month == 4 && date.day == 22).then(|| Look {
        window: 0.7,
        lights: 0.5,
        palette: Palette::Green,
        motif: Motif::Globe,
        ..look("earth day")
    })
}

fn mothers_day(date: Date) -> Option<Look> {
    let sunday = nth_weekday(date.year, 5, 6, 2);
    (-1..=0).contains(&offset(date, sunday)).then(|| Look {
        window: 0.7,
        lights: 0.4,
        palette: Palette::Pink,
        motif: Motif::Flower,
        ..look("mothers day")
    })
}

fn pride(date: Date) -> Option<Look> {
    if date.month != 6 {
        return None;
    }
    let s = 0.5 + 0.5 * fixed(date, 6, 28, 27, 2);
    Some(Look { window: 0.7, lights: 0.5 * s + 0.1, palette: Palette::Rainbow, ..look("pride") })
}

fn midsummer(date: Date) -> Option<Look> {
    let s = fixed(date, 6, 21, 2, 2);
    (s > 0.0).then(|| Look {
        window: 0.8,
        lights: 0.7,
        palette: Palette::Gold,
        motif: Motif::Flower,
        ..look("midsummer")
    })
}

fn canada_day(date: Date) -> Option<Look> {
    let s = fixed(date, 7, 1, 1, 0);
    (s > 0.0).then(|| Look {
        window: 0.9,
        lights: s,
        palette: Palette::RedWhite,
        motif: Motif::Maple,
        fireworks: Some(Fireworks { per_minute: 5.0 * s * s, radius: 0.085, palette: FireworkPalette::RedWhite }),
        drift: Some(Drift { shape: DriftShape::Maple, amount: 0.35 * s, colour: Some(MAPLE_RED), rising: false }),
        ..look("canada day")
    })
}

fn independence_day(date: Date) -> Option<Look> {
    let s = fixed(date, 7, 4, 1, 1);
    (s > 0.0).then(|| Look {
        window: 0.9,
        lights: s,
        palette: Palette::Tricolour,
        motif: Motif::Star,
        fireworks: Some(Fireworks { per_minute: 6.0 * s * s, radius: 0.09, palette: FireworkPalette::Tricolour }),
        ..look("independence day")
    })
}

fn bastille_day(date: Date) -> Option<Look> {
    let s = fixed(date, 7, 14, 0, 0);
    (s > 0.0).then(|| Look {
        window: 0.9,
        lights: 0.9,
        palette: Palette::Tricolour,
        fireworks: Some(Fireworks { per_minute: 5.0, radius: 0.085, palette: FireworkPalette::Tricolour }),
        ..look("bastille day")
    })
}

fn mid_autumn(date: Date) -> Option<Look> {
    let off = from_table(date, &MID_AUTUMN)?;
    let s = around(off, 1, 1);
    (s > 0.0).then(|| Look {
        window: 0.9,
        lights: 0.6 * s,
        palette: Palette::Gold,
        motif: Motif::Lantern,
        drift: Some(Drift { shape: DriftShape::Lantern, amount: 0.3 + 0.5 * s, colour: Some(LANTERN_GOLD), rising: true }),
        ..look("mid-autumn")
    })
}

fn thanksgiving(date: Date) -> Option<Look> {
    let us = nth_weekday(date.year, 11, 3, 4);
    let canada = nth_weekday(date.year, 10, 0, 2);
    let s = around(offset(date, us), 3, 1).max(around(offset(date, canada), 3, 1));
    (s > 0.0).then(|| Look {
        window: 0.9,
        lights: 0.5 * s,
        palette: Palette::Gold,
        drift: Some(Drift { shape: DriftShape::Leaf, amount: 0.3 + 0.7 * s, colour: Some(AMBER_LEAF), rising: false }),
        guest: Some(Guest { beast: crate::wildlife::Beast::Turkey, per_hour: 12.0 * s }),
        ..look("thanksgiving")
    })
}

fn day_of_the_dead(date: Date) -> Option<Look> {
    (date.month == 11 && date.day <= 2).then(|| Look {
        window: 1.0,
        lights: 0.7,
        palette: Palette::Gold,
        motif: Motif::Candles,
        count: 3,
        ..look("day of the dead")
    })
}

fn bonfire_night(date: Date) -> Option<Look> {
    let s = fixed(date, 11, 5, 1, 1);
    (s > 0.0).then(|| Look {
        window: 0.8,
        fireworks: Some(Fireworks { per_minute: 4.0 * s * s, radius: 0.08, palette: FireworkPalette::Gold }),
        drift: Some(Drift { shape: DriftShape::Ember, amount: 0.3 + 0.5 * s, colour: Some(EMBER), rising: true }),
        ..look("bonfire night")
    })
}

fn remembrance(date: Date) -> Option<Look> {
    let s = fixed(date, 11, 11, 6, 0);
    (s > 0.0).then(|| Look { window: 0.7, motif: Motif::Poppy, ..look("remembrance") })
}

fn advent(date: Date) -> Option<Look> {
    // The four Sundays before Christmas: the last is the Sunday before the
    // 25th.
    let christmas = Date { year: date.year, month: 12, day: 25 };
    let back = i64::from(weekday(christmas)) + 1; // days back to the Sunday before
    let fourth = day_number(christmas) - back;
    let first = fourth - 21;
    let today = day_number(date);
    if today < first || today >= day_number(christmas) - 1 {
        return None;
    }
    let weeks = ((today - first) / 7 + 1).min(4);
    Some(Look { window: 0.8, motif: Motif::Candles, count: weeks as u8, ..look("advent") })
}

fn blossom(date: Date) -> Option<Look> {
    // Cherry blossom: the first petals in late March, the most in early
    // April, the last by mid-April.
    let s = around(offset(date, Date { year: date.year, month: 4, day: 3 }), 10, 11);
    (s > 0.0).then(|| Look {
        drift: Some(Drift { shape: DriftShape::Petal, amount: 0.15 + 0.6 * s, colour: Some(PETAL), rising: false }),
        ..look("blossom")
    })
}

fn autumn_leaves(date: Date) -> Option<Look> {
    // A few leaves blowing from October to the middle of November.
    let s = around(offset(date, Date { year: date.year, month: 10, day: 24 }), 24, 22);
    (s > 0.0).then(|| Look {
        drift: Some(Drift { shape: DriftShape::Leaf, amount: 0.1 + 0.3 * s, colour: Some(AMBER_LEAF), rising: false }),
        ..look("autumn leaves")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(year: i32, month: u8, day: u8) -> Look {
        festival(Date { year, month, day })
    }

    #[test]
    fn day_arithmetic_round_trips_and_names_the_weekday() {
        for (y, m, d) in [(1970, 1, 1), (2000, 2, 29), (2026, 12, 25), (2035, 12, 31), (2024, 3, 1)] {
            assert_eq!(from_days(days(y, m, d)), Date { year: y, month: m, day: d });
        }
        assert_eq!(days(1970, 1, 1), 0);
        // 25 December 2026 is a Friday; 4 July 2026 a Saturday.
        assert_eq!(weekday(Date { year: 2026, month: 12, day: 25 }), 4);
        assert_eq!(weekday(Date { year: 2026, month: 7, day: 4 }), 5);
    }

    #[test]
    fn easter_is_right_for_known_years() {
        for (year, month, day) in [(2024, 3, 31), (2025, 4, 20), (2026, 4, 5), (2027, 3, 28), (2028, 4, 16), (2029, 4, 1), (2030, 4, 21), (2038, 4, 25)] {
            assert_eq!(easter(year), Date { year, month, day }, "{year}");
        }
    }

    #[test]
    fn the_weekday_rules_find_the_thanksgivings_and_mothers_day() {
        // US Thanksgiving: 26 Nov 2026, 25 Nov 2027; Canada's: 12 Oct 2026;
        // Mother's Day: 10 May 2026, 9 May 2027.
        assert_eq!(nth_weekday(2026, 11, 3, 4), Date { year: 2026, month: 11, day: 26 });
        assert_eq!(nth_weekday(2027, 11, 3, 4), Date { year: 2027, month: 11, day: 25 });
        assert_eq!(nth_weekday(2026, 10, 0, 2), Date { year: 2026, month: 10, day: 12 });
        assert_eq!(nth_weekday(2026, 5, 6, 2), Date { year: 2026, month: 5, day: 10 });
        assert_eq!(nth_weekday(2027, 5, 6, 2), Date { year: 2027, month: 5, day: 9 });
    }

    #[test]
    fn fixed_festivals_build_to_their_day() {
        assert_eq!(on(2026, 2, 8).name, "");
        let build: Vec<f32> = (10..=14).map(|d| on(2026, 2, d).lights).collect();
        assert!(build.windows(2).all(|w| w[0] <= w[1]) && build[0] > 0.0, "{build:?}");
        assert_eq!(on(2026, 2, 14).motif, Motif::Heart);
        assert_eq!(on(2031, 2, 15).name, "", "the day after");
        assert_eq!(on(2026, 3, 17).motif, Motif::Shamrock);
        assert_eq!(on(2026, 3, 14).motif, Motif::Pi);
        assert_eq!(on(2026, 7, 4).palette, Palette::Tricolour);
        assert!(on(2026, 7, 4).fireworks.is_some() && on(2026, 7, 1).fireworks.is_some());
        assert_eq!(on(2026, 7, 14).name, "bastille day");
        assert_eq!(on(2026, 11, 5).fireworks.map(|f| f.palette), Some(FireworkPalette::Gold));
        assert_eq!(on(2026, 11, 11).motif, Motif::Poppy);
    }

    #[test]
    fn a_rabbit_calls_in_easter_week_and_a_turkey_at_thanksgiving() {
        let guest = |m, d| festival(Date::md(m, d).in_year(2027)).guest.map(|g| g.beast);
        assert_eq!(guest(3, 27), Some(crate::wildlife::Beast::Rabbit));
        assert_eq!(guest(3, 10), None);
        assert_eq!(guest(11, 25), Some(crate::wildlife::Beast::Turkey));
        assert_eq!(guest(9, 10), None);
    }

    #[test]
    fn easter_week_follows_the_year() {
        // Easter 2026 is 5 April and 2027's is 28 March.
        assert_eq!(on(2026, 4, 5).motif, Motif::Egg);
        assert_eq!(on(2026, 4, 3).motif, Motif::Egg);
        assert_eq!(on(2026, 4, 6).motif, Motif::Egg);
        assert_ne!(on(2026, 4, 8).motif, Motif::Egg);
        assert_eq!(on(2027, 3, 28).motif, Motif::Egg);
        assert_ne!(on(2027, 4, 5).motif, Motif::Egg);
    }

    #[test]
    fn advent_lights_one_more_candle_each_sunday() {
        // Advent Sundays 2027: 28 Nov, 5, 12 and 19 Dec (2026's Hanukkah is in the way).
        let candles = |m, d| {
            let l = on(2027, m, d);
            (l.motif, l.count)
        };
        assert_eq!(candles(11, 27).0, Motif::None);
        assert_eq!(candles(11, 28), (Motif::Candles, 1));
        assert_eq!(candles(12, 5), (Motif::Candles, 2));
        assert_eq!(candles(12, 12), (Motif::Candles, 3));
        assert_eq!(candles(12, 19), (Motif::Candles, 4));
        assert_eq!(candles(12, 23), (Motif::Candles, 4));
    }

    #[test]
    fn kwanzaa_lights_a_candle_a_day_from_boxing_day() {
        for (month, day, lit) in [(12, 26, 1), (12, 27, 2), (12, 31, 6), (1, 1, 7)] {
            let year = if month == 1 { 2027 } else { 2026 };
            let l = on(year, month, day);
            assert_eq!((l.motif, l.count), (Motif::Kinara, lit), "{month}-{day}");
        }
        assert_ne!(on(2027, 1, 2).motif, Motif::Kinara);
    }

    #[test]
    fn a_festival_merge_takes_the_first_say_and_the_most_light() {
        // Bonfire Night gives fireworks and embers, Remembrance the poppy.
        let l = on(2026, 11, 5);
        assert!(l.fireworks.is_some() && l.drift.is_some());
        assert_eq!(l.name, "bonfire night");
        assert!(l.window >= 0.8);
        let quiet = on(2026, 9, 10);
        assert_eq!(quiet, Look::NONE);
    }

    #[test]
    fn the_moving_festivals_follow_their_tables() {
        // Lunar New Year 2027 is 6 February, with the Lantern Festival on the 20th.
        assert_eq!(on(2027, 2, 6).motif, Motif::Lantern);
        assert_eq!(on(2027, 2, 20).name, "lunar new year");
        assert_eq!(on(2027, 2, 22).name.contains("lunar"), false);
        // Diwali 2026 is 8 November, five days of lamps.
        assert_eq!(on(2026, 11, 8).motif, Motif::Diya);
        assert_eq!(on(2026, 11, 6).motif, Motif::Diya);
        assert_ne!(on(2026, 11, 11).motif, Motif::Diya);
        // Hanukkah 2026: the first candle on 4 December, the eighth on the 11th.
        let night = |y, m, d| {
            let l = on(y, m, d);
            (l.motif, l.count)
        };
        assert_eq!(night(2026, 12, 4), (Motif::Menorah, 1));
        assert_eq!(night(2026, 12, 11), (Motif::Menorah, 8));
        assert_ne!(night(2026, 12, 12).0, Motif::Menorah);
        assert_ne!(night(2026, 12, 3).0, Motif::Menorah);
        // Hanukkah 2027 starts on Christmas Eve: the menorah shows, but the
        // lights keep their Christmas colours.
        let eve = on(2027, 12, 24);
        assert_eq!((eve.motif, eve.palette), (Motif::Menorah, Palette::Classic));
        assert_eq!(on(2026, 12, 6).palette, Palette::Blue);
        // Ramadan 2029 began on 16 January; Eid al-Fitr 2026 is 20 March.
        assert_eq!(on(2029, 1, 20).motif, Motif::Crescent);
        assert_eq!(on(2026, 3, 20).name, "eid");
        // Past the tables nothing is shown, and nothing breaks.
        assert_ne!(on(2040, 11, 8).motif, Motif::Diya);
    }
}
