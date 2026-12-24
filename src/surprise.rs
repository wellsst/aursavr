//! The odd random surprise: on a day with no festival, now and then something
//! unexpected crosses the sky. A comet, a fireball, an aeroplane, a flying
//! saucer, a few lanterns, or a ring of cloud round the moon. All of it is a
//! pure function of the date, the time and the screen's seed, so there is no
//! state; and a screen has its own sky, so two screens do not see the same one.

use crate::calendar::Date;
use crate::camera::stretch_unit;
use crate::festivals::days;
use crate::meteor::Meteor;
use crate::satellite::Satellite;

/// Time is cut into slots of this many seconds; a slot has at most one thing.
const SLOT: f64 = 180.0;

/// The share of days with surprises in them, and of those a slot that has one.
const DAYS: f64 = 1.0 / 3.0;
const BUSY_SLOT: f64 = 0.45;

/// A flying saucer as it is at this moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ufo {
    /// Where it is, in screen coordinates: x as a fraction of the width from
    /// the centre, y in screen heights up from the bottom.
    pub place: [f32; 2],
    /// How much it shows, 0..1 (it fades in and out of sight).
    pub glow: f32,
}

/// What is going on in the sky now beyond the ordinary.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Surprise {
    /// A comet or a fireball, in place of a shooting star.
    pub meteor: Option<Meteor>,
    /// An aeroplane, blinking, drawn as the satellite is.
    pub plane: Option<Satellite>,
    pub ufo: Option<Ufo>,
    /// Lanterns floating up all day (the strength of the drift, 0 for none).
    pub lanterns: f32,
    /// A ring of cloud round the moon, if it shows (0 for none).
    pub ring: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Comet,
    Fireball,
    Plane,
    Ufo,
}

/// Whether the day is quiet enough for surprises: no occasion has the sky.
/// (1 April is always open to a flying saucer.)
pub fn open_to_surprises(date: Date, quiet: bool) -> bool {
    quiet || april_fools(date)
}

/// A hash of the date alone (every screen agrees which days are surprising).
fn day_unit(date: Date, salt: u32) -> f64 {
    stretch_unit(days(date.year, date.month, date.day) as u32, 0, 0x2545_f491 ^ salt)
}

/// 1 April is the day for a flying saucer.
fn april_fools(date: Date) -> bool {
    date.month == 4 && date.day == 1
}

/// Whether `date` has surprises in it.
fn surprising(date: Date) -> bool {
    april_fools(date) || day_unit(date, 1) < DAYS
}

/// What the surprise on `date` is all day, if it is one that stays: lanterns
/// floating up, or a ring round the moon.
fn steady(date: Date) -> Option<bool> {
    let pick = day_unit(date, 2);
    (surprising(date) && !april_fools(date) && pick < 0.25).then_some(pick < 0.12)
}

/// The surprises in the sky on `date` at wall-clock time `t` seconds, over a
/// screen with `seed`.
pub fn surprise(date: Date, t: f32, seed: u32) -> Surprise {
    let mut out = Surprise::default();
    if !surprising(date) || !t.is_finite() {
        return out;
    }
    if let Some(lanterns) = steady(date) {
        // Lanterns one day in 12 or so of the surprising ones, the ring the
        // rest (it shows only when the moon does).
        if lanterns {
            out.lanterns = 0.05;
        } else {
            out.ring = 1.0;
        }
        return out;
    }
    let t = f64::from(t).max(0.0);
    let slot = (t / SLOT).floor();
    // (Each screen has its own sky, so the day's key is mixed with its seed.)
    let key = (days(date.year, date.month, date.day) as u32) ^ seed.rotate_left(13);
    let unit = |salt: u32| stretch_unit(key, slot as u32, 0x1f83_d9ab ^ salt);
    let busy = if april_fools(date) { 0.8 } else { BUSY_SLOT };
    if unit(1) >= busy {
        return out;
    }
    let kind = if april_fools(date) {
        Kind::Ufo
    } else {
        match (unit(2) * 4.0) as u32 {
            0 => Kind::Comet,
            1 => Kind::Fireball,
            2 => Kind::Plane,
            _ => Kind::Ufo,
        }
    };
    let life = match kind {
        Kind::Comet => 110.0,
        Kind::Fireball => 3.2,
        Kind::Plane => 50.0,
        Kind::Ufo => 30.0,
    };
    let age = t - slot * SLOT - unit(3) * (SLOT - life);
    if !(0.0..life).contains(&age) {
        return out;
    }
    let progress = age / life;
    let side = if unit(4) < 0.5 { -1.0 } else { 1.0 };
    // 0 at either end, 1 for most of it: how much it shows.
    let fade = (progress / 0.1).min((1.0 - progress) / 0.1).clamp(0.0, 1.0);
    match kind {
        Kind::Comet | Kind::Fireball => {
            let fall = (if kind == Kind::Comet { 14.0 + 16.0 * unit(5) } else { 25.0 + 30.0 * unit(5) }).to_radians();
            let (length, tail, glow) = if kind == Kind::Comet { (0.3, 0.2, 0.55) } else { (0.45, 0.28, 1.0) };
            let travel = length * progress;
            out.meteor = Some(Meteor {
                start: [(0.7 * unit(6) - 0.35) as f32, (0.68 + 0.25 * unit(7)) as f32],
                dir: [(side * fall.cos()) as f32, (-fall.sin()) as f32],
                travel: travel as f32,
                tail: travel.min(tail) as f32,
                glow: (glow * fade) as f32,
            });
        }
        Kind::Plane => {
            let x = side * 0.62 * (2.0 * progress - 1.0);
            let y = (0.4 + 0.25 * unit(5)) + (0.1 * unit(6) - 0.05) * (2.0 * progress - 1.0);
            // A strobe flashes now and then, and a dim steady light between.
            let flash = if (age * 0.8).fract() < 0.1 { 1.3 } else { 0.22 };
            out.plane = Some(Satellite { place: [x as f32, y as f32], glow: (flash * fade) as f32 });
        }
        Kind::Ufo => {
            out.ufo = Some(Ufo { place: ufo_place(age, unit(5), unit(6), unit(7), unit(8)), glow: fade as f32 });
        }
    }
    out
}

/// Where a saucer is `age` seconds in: it hangs still, then darts to
/// somewhere else, four times over.
fn ufo_place(age: f64, a: f64, b: f64, c: f64, d: f64) -> [f32; 2] {
    // Four stops, each about 7.5 s: 6 s of hovering and 1.5 s of darting.
    let stops = [(a - 0.5) * 0.7, (b - 0.5) * 0.7, (c - 0.5) * 0.7, (d - 0.5) * 0.7];
    let heights = [0.55 + 0.25 * b, 0.55 + 0.25 * c, 0.55 + 0.25 * d, 0.55 + 0.25 * a];
    let leg = (age / 7.5).floor().clamp(0.0, 3.0) as usize;
    let into = age - leg as f64 * 7.5;
    let dart = ((into - 6.0) / 1.5).clamp(0.0, 1.0);
    let eased = dart * dart * (3.0 - 2.0 * dart);
    let next = (leg + 1).min(3);
    let x = stops[leg] + (stops[next] - stops[leg]) * eased;
    let y = heights[leg] + (heights[next] - heights[leg]) * eased + 0.004 * (age * 1.7).sin();
    [x as f32, y as f32]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Everything in a day, a sample every ten seconds.
    fn day_of(date: Date, seed: u32) -> Vec<Surprise> {
        (0..8640).map(|i| surprise(date, i as f32 * 10.0, seed)).collect()
    }

    fn any_in(date: Date, seed: u32) -> bool {
        day_of(date, seed).iter().any(|s| *s != Surprise::default())
    }

    #[test]
    fn about_a_third_of_days_have_surprises_and_the_rest_are_quiet() {
        let start = days(2027, 1, 1);
        let with = (0..365).filter(|&n| any_in(crate::festivals::from_days(start + n), 3)).count();
        assert!((90..=150).contains(&with), "{with} days of 365");
    }

    #[test]
    fn a_busy_day_shows_every_kind_over_a_few_weeks() {
        let start = days(2027, 1, 1);
        let (mut comet, mut ball, mut plane, mut ufo, mut lanterns, mut ring) = (0, 0, 0, 0, 0, 0);
        for n in 0..120 {
            for s in day_of(crate::festivals::from_days(start + n), 3) {
                comet += usize::from(s.meteor.is_some_and(|m| m.tail > 0.1 && m.glow < 0.7));
                ball += usize::from(s.meteor.is_some_and(|m| m.glow > 0.8));
                plane += usize::from(s.plane.is_some());
                ufo += usize::from(s.ufo.is_some());
                lanterns += usize::from(s.lanterns > 0.0);
                ring += usize::from(s.ring > 0.0);
            }
        }
        assert!(comet > 0 && ball > 0 && plane > 0 && ufo > 0 && lanterns > 0 && ring > 0,
            "comet {comet}, fireball {ball}, plane {plane}, ufo {ufo}, lanterns {lanterns}, ring {ring}");
    }

    #[test]
    fn april_fools_day_brings_a_flying_saucer_to_every_screen() {
        for seed in [1, 2, 3, 77] {
            let saucers = day_of(Date::md(4, 1).in_year(2027), seed).iter().filter(|s| s.ufo.is_some()).count();
            assert!(saucers > 60, "seed {seed}: only {saucers} samples");
        }
    }

    #[test]
    fn what_flies_stays_on_the_screen_and_in_the_upper_sky() {
        let start = days(2027, 1, 1);
        for n in 0..60 {
            for s in day_of(crate::festivals::from_days(start + n), 5) {
                if let Some(u) = s.ufo {
                    assert!(u.place[0].abs() < 0.4 && (0.5..0.85).contains(&u.place[1]), "{u:?}");
                    assert!((0.0..=1.0).contains(&u.glow));
                }
                if let Some(p) = s.plane {
                    assert!(p.place[0].abs() <= 0.63 && (0.3..0.75).contains(&p.place[1]) && p.glow >= 0.0, "{p:?}");
                }
                if let Some(m) = s.meteor {
                    assert!(m.tail <= m.travel + 1e-6 && m.glow >= 0.0 && m.glow <= 1.0, "{m:?}");
                }
            }
        }
    }

    #[test]
    fn it_is_a_pure_function_and_each_screen_has_its_own_sky() {
        let date = Date::md(4, 1).in_year(2027);
        assert_eq!(surprise(date, 500.0, 9), surprise(date, 500.0, 9));
        let a = day_of(date, 1);
        let b = day_of(date, 2);
        assert!(a != b, "two screens saw the same saucers");
        assert_eq!(surprise(date, f32::NAN, 1), Surprise::default());
    }

    #[test]
    fn the_saucer_darts_between_hovers() {
        // Hovering: nearly still across a second; darting: it moves a lot.
        let hover = (ufo_place(3.0, 0.1, 0.9, 0.3, 0.7), ufo_place(4.0, 0.1, 0.9, 0.3, 0.7));
        let dart = (ufo_place(6.5, 0.1, 0.9, 0.3, 0.7), ufo_place(7.0, 0.1, 0.9, 0.3, 0.7));
        let far = |p: ([f32; 2], [f32; 2])| (p.0[0] - p.1[0]).hypot(p.0[1] - p.1[1]);
        assert!(far(hover) < 0.01 && far(dart) > 0.05, "{} {}", far(hover), far(dart));
    }
}
