//! Wildlife: animals that pass now and then: geese, an owl, and a fox or a
//! deer on the ground. Like the shooting stars they are scheduled as a pure
//! function of time and seed, so there is no state.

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
    /// Whether this is an owl (one bird, `count == 1`, with broad wings and
    /// a slow beat) and not geese.
    pub owl: bool,
    /// Whether this is Father Christmas's sleigh: `count` is then the sleigh
    /// and the reindeer drawing it (so one less than that many reindeer).
    pub sleigh: bool,
}

/// An owl gliding across the sky, as it is at this moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Owl {
    /// How high it flies, in screen heights up from the bottom.
    pub y: f32,
    /// Which way it goes: 1 to the right, -1 to the left.
    pub dir: f32,
    /// How far across the sky it is, 0 (just coming in) to 1 (just gone).
    pub progress: f32,
    /// Its wingspan, in screen heights.
    pub size: f32,
    /// Where the wings are in their beat, 0..1.
    pub beat: f32,
}

/// An animal that walks on the ground.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Beast {
    Fox,
    Deer,
    /// A festival's guest (see [`guest`]): Easter's rabbit and Thanksgiving's
    /// turkey.
    Rabbit,
    Turkey,
}

/// A fox or a deer walking on the near ground, as it is at this moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Visitor {
    pub beast: Beast,
    /// Where it stands: a fraction of the screen's width from the middle.
    pub x: f32,
    /// Which way it faces: 1 to the right, -1 to the left.
    pub dir: f32,
    /// Its height, from the ground to the top of its head or ears, in screen
    /// heights.
    pub size: f32,
    /// Where its legs are in their stride, 0..1.
    pub gait: f32,
}

/// A loon on the lake, as it is at this moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loon {
    /// Where it floats: a fraction of the screen's width from the middle.
    pub x: f32,
    /// How high on the screen its waterline is, in screen heights.
    pub y: f32,
    /// Which way it faces: 1 to the right, -1 to the left.
    pub dir: f32,
    /// Its length, in screen heights.
    pub size: f32,
    /// How far under it is, 0 afloat to 1 gone.
    pub sunk: f32,
    /// A ring spreading on the water: where (as `x`) and how old, 0 new to 1
    /// gone (more than 1 for none).
    pub ring_x: f32,
    pub ring: f32,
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
        owl: false,
        sleigh: false,
    })
}

/// The owl in the sky at wall-clock time `t` seconds, if any, with
/// `per_hour` of them on average. It glides low and slowly, so it takes a
/// little under a minute to cross.
pub fn owl(t: f32, per_hour: f32, seed: u32) -> Option<Owl> {
    if !(per_hour > 0.0 && t.is_finite()) {
        return None;
    }
    let t = f64::from(t).max(0.0);
    let slot = (t / SLOT).floor();
    let unit = |salt: u32| stretch_unit(seed, slot as u32, 0x1b87_3593 ^ salt);
    if unit(1) >= (f64::from(per_hour) * SLOT / 3600.0).min(1.0) {
        return None;
    }
    let life = 28.0 + 12.0 * unit(2);
    let age = t - slot * SLOT - unit(3) * (SLOT - life);
    if !(0.0..life).contains(&age) {
        return None;
    }
    let beats_per_second = 1.3 + 0.4 * unit(4);
    Some(Owl {
        y: (0.38 + 0.24 * unit(5)) as f32,
        dir: if unit(6) < 0.5 { -1.0 } else { 1.0 },
        progress: (age / life) as f32,
        size: (0.042 + 0.01 * unit(7)) as f32,
        beat: (age * beats_per_second).fract() as f32,
    })
}

/// The sleigh and its six reindeer, drawn as seven things in a line.
pub const SLEIGH_TEAM: u32 = 7;

/// Father Christmas's sleigh in the sky at wall-clock time `t` seconds, if
/// any, with `per_hour` of them on average (12 is one in every slot). It
/// crosses in about a minute, a little lower than geese, the reindeer
/// bounding in front of it.
pub fn sleigh(t: f32, per_hour: f32, seed: u32) -> Option<Flock> {
    if !(per_hour > 0.0 && t.is_finite()) {
        return None;
    }
    let t = f64::from(t).max(0.0);
    let slot = (t / SLOT).floor();
    let unit = |salt: u32| stretch_unit(seed, slot as u32, 0x3c6e_f372 ^ salt);
    if unit(1) >= (f64::from(per_hour) * SLOT / 3600.0).min(1.0) {
        return None;
    }
    let life = 50.0 + 20.0 * unit(2);
    let age = t - slot * SLOT - unit(3) * (SLOT - life);
    if !(0.0..life).contains(&age) {
        return None;
    }
    Some(Flock {
        y: (0.5 + 0.3 * unit(5)) as f32,
        dir: if unit(6) < 0.5 { -1.0 } else { 1.0 },
        progress: (age / life) as f32,
        size: 0.024,
        count: SLEIGH_TEAM,
        // The reindeer's stride: a bound about twice a second.
        beat: (age * 2.0).fract() as f32,
        owl: false,
        sleigh: true,
    })
}

impl From<Owl> for Flock {
    /// An owl is drawn as a flock of one, with the owl's own wings.
    fn from(o: Owl) -> Flock {
        Flock { y: o.y, dir: o.dir, progress: o.progress, size: o.size, count: 1, beat: o.beat, owl: true, sleigh: false }
    }
}

/// The loon on the lake at wall-clock time `t` seconds, if any, with
/// `per_hour` of them on average. It swims the whole width in two and a half
/// to four minutes, diving twice (a ring on the water where it goes under,
/// and another where it comes up), and is off the screen at either end.
pub fn loon(t: f32, per_hour: f32, seed: u32) -> Option<Loon> {
    if !(per_hour > 0.0 && t.is_finite()) {
        return None;
    }
    let t = f64::from(t).max(0.0);
    let slot = (t / WALK_SLOT).floor();
    let unit = |salt: u32| stretch_unit(seed, slot as u32, 0x68e3_1da4 ^ salt);
    if unit(1) >= (f64::from(per_hour) * WALK_SLOT / 3600.0).min(1.0) {
        return None;
    }
    let life = 150.0 + 90.0 * unit(2);
    let age = t - slot * WALK_SLOT - unit(3) * (WALK_SLOT - life);
    if !(0.0..life).contains(&age) {
        return None;
    }
    let dir: f32 = if unit(4) < 0.5 { -1.0 } else { 1.0 };
    let x_at = |age: f64| dir * (2.0 * LOON_REACH * age / life - LOON_REACH) as f32;
    // Higher on the screen is farther off, and smaller.
    let far = unit(5);
    let y = 0.07 + 0.08 * far;
    let size = 0.055 - 0.025 * far;
    // Two dives, in the first and the second half of the swim, each lasting
    // a quarter of a minute or so: under in a second and a half, up in one.
    let (mut sunk, mut ring_x, mut ring) = (0.0f64, 0.0f32, 2.0f32);
    for (k, (earliest, spread)) in [(0.12, 0.2), (0.55, 0.15)].into_iter().enumerate() {
        let go = life * (earliest + spread * unit(6 + k as u32));
        let stay = 14.0 + 10.0 * unit(8 + k as u32);
        let into = age - go;
        if (0.0..stay).contains(&into) {
            let (down, up) = (1.6, 1.2);
            let smooth = |x: f64| x * x * (3.0 - 2.0 * x);
            sunk = if into < down {
                smooth(into / down)
            } else if into > stay - up {
                smooth((stay - into) / up)
            } else {
                1.0
            };
        }
        if (0.0..RING_LIFE).contains(&into) {
            (ring_x, ring) = (x_at(go), (into / RING_LIFE) as f32);
        }
        let up = age - (go + stay);
        if (0.0..RING_LIFE).contains(&up) {
            (ring_x, ring) = (x_at(go + stay), (up / RING_LIFE) as f32);
        }
    }
    Some(Loon { x: x_at(age), y: y as f32, dir, size: size as f32, sunk: sunk as f32, ring_x, ring })
}

/// How far from the middle (in screen widths) a loon comes in and goes out.
const LOON_REACH: f64 = 0.7;
/// How long a ring spreads on the water, in seconds.
const RING_LIFE: f64 = 6.0;

/// A walker's slot is longer than a flock's, to hold a slow walk across the
/// whole screen.
const WALK_SLOT: f64 = 600.0;
/// How far from the middle (in screen widths) a walker comes in and goes out:
/// beyond the edges, so that it never appears from nowhere, even on a screen
/// held upright (a deer is about 0.2 widths long on one 9:16).
const WALK_REACH: f64 = 0.75;

/// How long a beast takes to cross, its height (screen heights) and how many
/// strides (or hops) it makes a second, from two hashes in 0..1.
fn walk_of(beast: Beast, a: f64, b: f64) -> (f64, f64, f64) {
    match beast {
        Beast::Fox => (70.0 + 40.0 * a, 0.021 + 0.004 * b, 1.9),
        Beast::Deer => (140.0 + 60.0 * a, 0.045 + 0.01 * b, 0.85),
        Beast::Rabbit => (55.0 + 25.0 * a, 0.026 + 0.003 * b, 1.6),
        Beast::Turkey => (100.0 + 40.0 * a, 0.040 + 0.004 * b, 0.9),
    }
}

/// The fox or deer on the ground at wall-clock time `t` seconds, if any, with
/// `per_hour` of them on average. A deer crosses in two to three minutes, a
/// fox (smaller and quicker) in a little over a minute.
pub fn visitor(t: f32, per_hour: f32, seed: u32) -> Option<Visitor> {
    if !(per_hour > 0.0 && t.is_finite()) {
        return None;
    }
    let t = f64::from(t).max(0.0);
    let slot = (t / WALK_SLOT).floor();
    let unit = |salt: u32| stretch_unit(seed, slot as u32, 0x5bd1_e995 ^ salt);
    if unit(1) >= (f64::from(per_hour) * WALK_SLOT / 3600.0).min(1.0) {
        return None;
    }
    let beast = if unit(2) < 0.5 { Beast::Fox } else { Beast::Deer };
    let (life, size, strides) = walk_of(beast, unit(3), unit(4));
    let age = t - slot * WALK_SLOT - unit(5) * (WALK_SLOT - life);
    if !(0.0..life).contains(&age) {
        return None;
    }
    let dir = if unit(6) < 0.5 { -1.0 } else { 1.0 };
    let across = (2.0 * WALK_REACH * age / life - WALK_REACH) as f32;
    Some(Visitor {
        beast,
        x: dir * across,
        dir,
        size: size as f32,
        gait: (age * strides).fract() as f32,
    })
}

/// A guest of the day (a rabbit at Easter, a turkey at Thanksgiving) on the
/// ground at wall-clock time `t` seconds, if any, with `per_hour` of them on
/// average. It crosses like the other walkers, but hops or struts.
pub fn guest(t: f32, per_hour: f32, seed: u32, beast: Beast) -> Option<Visitor> {
    if !(per_hour > 0.0 && t.is_finite()) {
        return None;
    }
    let t = f64::from(t).max(0.0);
    let slot = (t / WALK_SLOT).floor();
    let unit = |salt: u32| stretch_unit(seed, slot as u32, 0x2f0b_4a27 ^ salt);
    if unit(1) >= (f64::from(per_hour) * WALK_SLOT / 3600.0).min(1.0) {
        return None;
    }
    let (life, size, strides) = walk_of(beast, unit(3), unit(4));
    let age = t - slot * WALK_SLOT - unit(5) * (WALK_SLOT - life);
    if !(0.0..life).contains(&age) {
        return None;
    }
    let dir = if unit(6) < 0.5 { -1.0 } else { 1.0 };
    let across = (2.0 * WALK_REACH * age / life - WALK_REACH) as f32;
    Some(Visitor { beast, x: dir * across, dir, size: size as f32, gait: (age * strides).fract() as f32 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_guest_is_the_beast_asked_for_and_walks_the_whole_screen() {
        for (beast, rate) in [(Beast::Rabbit, 20.0), (Beast::Turkey, 20.0)] {
            let mut seen = Vec::new();
            for i in 0..(2 * 3600 * 2) {
                if let Some(v) = guest(i as f32 * 0.5, rate, 5, beast) {
                    assert_eq!(v.beast, beast);
                    assert!(v.x.abs() <= 0.76 && (0.0..1.0).contains(&v.gait) && v.size > 0.0, "{v:?}");
                    seen.push(v.x.abs());
                }
            }
            assert!(!seen.is_empty(), "{beast:?} never came");
            assert!(seen.iter().any(|x| *x < 0.2), "{beast:?} never crossed the middle");
        }
        assert_eq!(guest(100.0, 0.0, 5, Beast::Rabbit), None);
        assert_eq!(guest(f32::NAN, 10.0, 5, Beast::Turkey), None);
    }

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

    /// Passes of `thing` that start within `hours`, sampled twice a second.
    fn passes<T>(thing: impl Fn(f32) -> Option<T>, hours: u32) -> usize {
        let mut n = 0;
        let mut flying = false;
        for i in 0..hours * 7_200 {
            let now = thing(i as f32 * 0.5).is_some();
            n += usize::from(now && !flying);
            flying = now;
        }
        n
    }

    #[test]
    fn the_sleigh_crosses_in_about_a_minute_with_its_team_and_is_off_the_screen_at_both_ends() {
        let (mut lengths, mut run) = (Vec::new(), 0.0f64);
        let mut last = None::<Flock>;
        for i in 0..72_000 {
            match sleigh(i as f32 * 0.5, 12.0, 3) {
                Some(f) => {
                    if run == 0.0 {
                        assert!(f.progress < 0.02, "the sleigh appeared in mid-sky");
                    }
                    assert!(f.sleigh && !f.owl && f.count == SLEIGH_TEAM, "{f:?}");
                    assert!((0.5..=0.8).contains(&f.y), "y {}", f.y);
                    assert!(f.dir == 1.0 || f.dir == -1.0);
                    assert!((0.0..1.0).contains(&f.beat));
                    run += 0.5;
                    last = Some(f);
                }
                None if run > 0.0 => {
                    lengths.push(run);
                    assert!(last.unwrap().progress > 0.95, "left early");
                    run = 0.0;
                }
                None => {}
            }
        }
        assert!(lengths.len() >= 100, "{} crossings in 10 hours at 12 an hour", lengths.len());
        for l in lengths {
            assert!((49.5..=70.5).contains(&l), "a crossing of {l} s");
        }
    }

    #[test]
    fn the_sleigh_follows_its_rate_and_never_comes_unasked() {
        let few = passes(|t| sleigh(t, 3.0, 7), 20);
        assert!((30..=90).contains(&few), "{few} sleighs in 20 hours at 3 an hour");
        for rate in [0.0, -1.0, f32::NAN] {
            assert_eq!(passes(|t| sleigh(t, rate, 7), 5), 0, "sleigh at {rate}");
        }
        assert!(sleigh(f32::NAN, 12.0, 7).is_none() && sleigh(f32::INFINITY, 12.0, 7).is_none());
    }

    #[test]
    fn owls_and_visitors_follow_their_rates() {
        let owls = passes(|t| owl(t, 2.0, 7), 20);
        assert!((20..=62).contains(&owls), "{owls} owls in 20 hours at 2 an hour");
        let visitors = passes(|t| visitor(t, 2.0, 7), 20);
        assert!((25..=58).contains(&visitors), "{visitors} visitors in 20 hours at 2 an hour");
        for rate in [0.0, -1.0, f32::NAN] {
            assert_eq!(passes(|t| owl(t, rate, 7), 5), 0, "owl at {rate}");
            assert_eq!(passes(|t| visitor(t, rate, 7), 5), 0, "visitor at {rate}");
        }
    }

    #[test]
    fn an_owl_glides_across_in_under_a_minute_and_is_off_the_screen_at_both_ends() {
        let (mut seen, mut lengths, mut run) = (0, Vec::new(), 0.0f64);
        let mut last = None::<Owl>;
        for i in 0..72_000 {
            match owl(i as f32 * 0.5, 4.0, 3) {
                Some(o) => {
                    if run == 0.0 {
                        assert!(o.progress < 0.02, "an owl appeared in mid-sky");
                    }
                    assert!((0.38..=0.62).contains(&o.y), "y {}", o.y);
                    assert!(o.dir == 1.0 || o.dir == -1.0);
                    assert!((0.042..=0.052).contains(&o.size), "size {}", o.size);
                    assert!((0.0..1.0).contains(&o.beat));
                    run += 0.5;
                    last = Some(o);
                    seen += 1;
                }
                None => {
                    if run > 0.0 {
                        lengths.push(run);
                        assert!(last.unwrap().progress > 0.95, "left early");
                        run = 0.0;
                    }
                }
            }
        }
        assert!(seen > 500 && lengths.len() > 30);
        for l in lengths {
            assert!((27.5..=40.5).contains(&l), "a glide of {l} s");
        }
    }

    #[test]
    fn a_visitor_walks_the_whole_screen_slowly_and_is_off_it_at_both_ends() {
        let (mut deer, mut fox) = (0, 0);
        let (mut run, mut first, mut last) = (0.0f64, None::<Visitor>, None::<Visitor>);
        let mut finish = |run: f64, first: Visitor, last: Visitor| {
            match first.beast {
                Beast::Deer => {
                    deer += 1;
                    assert!((139.5..=200.5).contains(&run), "a deer's walk of {run} s");
                    assert!((0.045..=0.055).contains(&first.size), "deer size {}", first.size);
                }
                Beast::Fox => {
                    fox += 1;
                    assert!((69.5..=110.5).contains(&run), "a fox's walk of {run} s");
                    assert!((0.021..=0.025).contains(&first.size), "fox size {}", first.size);
                }
                Beast::Rabbit | Beast::Turkey => unreachable!("only a festival's guests are these"),
            }
            // It comes in beyond one edge and goes out beyond the other.
            assert!(first.x * first.dir < -0.7 && last.x * first.dir > 0.7, "{first:?} {last:?}");
        };
        for i in 0..144_000 {
            match visitor(i as f32 * 0.5, 6.0, 9) {
                Some(v) => {
                    let start = *first.get_or_insert(v);
                    assert_eq!((v.beast, v.dir, v.size), (start.beast, start.dir, start.size));
                    assert!((0.0..1.0).contains(&v.gait), "gait {}", v.gait);
                    run += 0.5;
                    last = Some(v);
                }
                None => {
                    if let (true, Some(f), Some(l)) = (run > 0.0, first, last) {
                        finish(run, f, l);
                    }
                    (run, first, last) = (0.0, None, None);
                }
            }
        }
        assert!(deer > 5 && fox > 5, "{deer} deer and {fox} foxes in 20 hours at 6 an hour");
    }

    #[test]
    fn loons_follow_their_rate_and_not_at_rate_zero() {
        let loons = passes(|t| loon(t, 2.0, 7), 20);
        assert!((25..=56).contains(&loons), "{loons} loons in 20 hours at 2 an hour");
        for rate in [0.0, -1.0, f32::NAN] {
            assert_eq!(passes(|t| loon(t, rate, 7), 5), 0, "loon at {rate}");
        }
    }

    #[test]
    fn a_loon_swims_the_whole_water_slowly_and_is_off_the_screen_at_both_ends() {
        let (mut seen, mut run) = (0, 0.0f64);
        let (mut first, mut last) = (None::<Loon>, None::<Loon>);
        for i in 0..144_000 {
            match loon(i as f32 * 0.5, 6.0, 5) {
                Some(l) => {
                    let start = *first.get_or_insert(l);
                    assert_eq!((l.dir, l.y, l.size), (start.dir, start.y, start.size));
                    assert!((0.07..=0.15).contains(&l.y), "y {}", l.y);
                    assert!((0.029..=0.056).contains(&l.size), "size {}", l.size);
                    assert!(l.dir == 1.0 || l.dir == -1.0);
                    assert!((0.0..=1.0).contains(&l.sunk) && l.ring >= 0.0, "{l:?}");
                    run += 0.5;
                    last = Some(l);
                }
                None => {
                    if let (true, Some(f), Some(l)) = (run > 0.0, first, last) {
                        seen += 1;
                        assert!((149.5..=240.5).contains(&run), "a swim of {run} s");
                        assert!(f.x * f.dir < -0.69 && l.x * f.dir > 0.69, "{f:?} {l:?}");
                    }
                    (run, first, last) = (0.0, None, None);
                }
            }
        }
        assert!(seen > 20, "{seen} swims");
    }

    #[test]
    fn a_loon_dives_twice_with_a_ring_at_each_end_of_each_dive() {
        // Find one full swim and walk through it a tenth of a second at a time.
        let start = (0..20_000)
            .map(|i| i as f32 * 0.5)
            .find(|&t| loon(t, 6.0, 5).is_some() && loon(t - 0.5, 6.0, 5).is_none())
            .expect("a loon");
        let (mut dives, mut rings, mut deepest) = (0, 0, 0.0f32);
        let (mut was_under, mut had_ring) = (false, false);
        let mut before = None::<Loon>;
        for i in 0..4_000 {
            let Some(l) = loon(start + i as f32 * 0.1, 6.0, 5) else { break };
            if let Some(b) = before {
                assert!((l.sunk - b.sunk).abs() < 0.2, "sunk jumped {} to {}", b.sunk, l.sunk);
                assert!((l.x - b.x).abs() < 0.001, "x jumped");
            }
            let under = l.sunk > 0.0;
            dives += usize::from(under && !was_under);
            let ring = l.ring < 1.0;
            rings += usize::from(ring && !had_ring);
            if ring {
                assert!(l.ring_x.abs() < 0.75, "ring at {}", l.ring_x);
            }
            deepest = deepest.max(l.sunk);
            (was_under, had_ring, before) = (under, ring, Some(l));
        }
        assert_eq!((dives, rings), (2, 4), "dives {dives}, rings {rings}");
        assert_eq!(deepest, 1.0);
    }

    #[test]
    fn loons_are_safe_for_any_time() {
        for t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -5.0, 1e30, f32::MAX] {
            if let Some(l) = loon(t, 600.0, 3) {
                assert!([l.x, l.y, l.size, l.sunk, l.ring_x, l.ring].iter().all(|v| v.is_finite()));
            }
        }
    }

    #[test]
    fn owls_and_visitors_are_safe_for_any_time() {
        for t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -5.0, 1e30, f32::MAX] {
            if let Some(o) = owl(t, 600.0, 3) {
                assert!([o.y, o.progress, o.size, o.beat].iter().all(|v| v.is_finite()));
            }
            if let Some(v) = visitor(t, 600.0, 3) {
                assert!([v.x, v.size, v.gait].iter().all(|v| v.is_finite()));
            }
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
