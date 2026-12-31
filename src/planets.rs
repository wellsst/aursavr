//! The planets: a pair of steady bright points among the stars, at fixed
//! places in the sky like the moon. They are for the look of it, not an
//! astronomer's chart: which two a screen has, and where, come from its seed,
//! so the same screen has the same pair night after night, and nothing jumps
//! at midnight.

use crate::camera::stretch_unit;

/// How many planets a screen has.
pub const PLANETS: usize = 2;

/// Which planet, by its look.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Venus,
    Jupiter,
    Mars,
    Saturn,
}

impl Kind {
    const ALL: [Kind; 4] = [Kind::Venus, Kind::Jupiter, Kind::Mars, Kind::Saturn];

    /// How bright it shows against the stars (a star is up to about 0.6).
    fn brightness(self) -> f32 {
        match self {
            Kind::Venus => 1.5,
            Kind::Jupiter => 1.15,
            Kind::Mars => 0.85,
            Kind::Saturn => 0.7,
        }
    }

    /// The number the shader knows it by (1 to 4; 0 is no planet).
    pub fn id(self) -> f32 {
        match self {
            Kind::Venus => 1.0,
            Kind::Jupiter => 2.0,
            Kind::Mars => 3.0,
            Kind::Saturn => 4.0,
        }
    }
}

/// A planet as the renderer draws it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Planet {
    pub kind: Kind,
    /// Where it hangs in the sky, which drifts with the stars: x as a
    /// fraction of the screen's width from the centre, y in screen heights
    /// up from the bottom.
    pub place: [f32; 2],
    pub brightness: f32,
}

/// How far a planet keeps from the moon (so from its glow) and from the other
/// planet, in screen heights on a screen about 1.5 times as wide as high.
const FROM_MOON: f32 = 0.32;
const FROM_EACH_OTHER: f32 = 0.15;

fn apart(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((a[0] - b[0]) * 1.5).hypot(a[1] - b[1])
}

/// The planets over a screen with `seed`, keeping clear of the moon at
/// `moon` (see [`crate::moon::Moon::place`]) when there is one.
pub fn planets(seed: u32, moon: Option<[f32; 2]>) -> [Planet; PLANETS] {
    let unit = |salt: u32| stretch_unit(seed, 0, 0x2a2d_61c3 ^ salt);
    // Two different kinds.
    let first = (unit(1) * 4.0) as usize % 4;
    let second = (first + 1 + (unit(2) * 3.0) as usize % 3) % 4;
    let kinds = [Kind::ALL[first], Kind::ALL[second]];
    let mut placed: Vec<[f32; 2]> = Vec::with_capacity(PLANETS);
    let mut out = [Planet { kind: kinds[0], place: [0.0; 2], brightness: 0.0 }; PLANETS];
    for (i, planet) in out.iter_mut().enumerate() {
        // Try places in turn; a handful nearly always clear the moon, and
        // the last resort is the far corner of the band from it.
        let mut chosen = None;
        for attempt in 0..32u32 {
            let salt = 16 + 2 * (attempt + 40 * i as u32);
            let place = [(0.84 * unit(salt) - 0.42) as f32, (0.36 + 0.42 * unit(salt + 1)) as f32];
            let clear = moon.map_or(true, |m| apart(place, m) >= FROM_MOON)
                && placed.iter().all(|&o| apart(place, o) >= FROM_EACH_OTHER);
            if clear {
                chosen = Some(place);
                break;
            }
        }
        let place = chosen.unwrap_or_else(|| {
            let side = if moon.map_or(0.0, |m| m[0]) > 0.0 { -1.0 } else { 1.0 };
            [side * (0.38 - 0.2 * i as f32), 0.4 + 0.06 * i as f32]
        });
        placed.push(place);
        *planet = Planet { kind: kinds[i], place, brightness: kinds[i].brightness() };
    }
    out
}

/// Where the Star of Bethlehem hangs over a screen with `seed`: a high place
/// of its own for each launch, so a bright point never sits on the same
/// pixels from one start to the next (the screen is for saving, not marking).
/// It keeps clear of the moon's place and the planets, whether or not they show,
/// so it holds still for good once the saver has started. Same units as
/// [`Planet::place`].
pub fn star_place(seed: u32) -> [f32; 2] {
    let moon = crate::moon::place(seed);
    // (The attempt goes in as the stretch number, not the salt: screens whose
    // seeds differ in a few low bits must not share a draw.)
    let unit = |n: u32| stretch_unit(seed, n, 0x7a1c_4d95);
    let planets = planets(seed, Some(moon));
    for attempt in 0..32u32 {
        let place = [(0.72 * unit(2 * attempt) - 0.36) as f32, (0.62 + 0.22 * unit(2 * attempt + 1)) as f32];
        if apart(place, moon) >= FROM_MOON && planets.iter().all(|p| apart(place, p.place) >= FROM_EACH_OTHER) {
            return place;
        }
    }
    // The far side of the sky from the moon always clears it.
    [if moon[0] > 0.0 { -0.34 } else { 0.34 }, 0.7]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::moon::moon;

    /// Distance between two places as a 16:9-ish screen would see it, in
    /// screen heights (x is a fraction of the width).
    fn apart(a: [f32; 2], b: [f32; 2]) -> f32 {
        ((a[0] - b[0]) * 1.5).hypot(a[1] - b[1])
    }

    #[test]
    fn two_different_planets_in_a_band_of_the_sky() {
        let mut pairs = std::collections::HashSet::new();
        for seed in 0..200 {
            let [a, b] = planets(seed, None);
            assert_ne!(a.kind, b.kind, "seed {seed}");
            for p in [a, b] {
                assert!((-0.42..=0.42).contains(&p.place[0]), "x {}", p.place[0]);
                assert!((0.36..=0.78).contains(&p.place[1]), "y {}", p.place[1]);
                assert!(p.brightness.is_finite() && p.brightness > 0.0);
            }
            assert!(apart(a.place, b.place) >= 0.15, "seed {seed}: crowded");
            pairs.insert((a.kind, b.kind));
        }
        assert!(pairs.len() >= 6, "only {} pairings", pairs.len());
    }

    #[test]
    fn the_same_screen_always_has_the_same_planets_and_screens_differ() {
        assert_eq!(planets(9, None), planets(9, None));
        assert_ne!(planets(1, None), planets(2, None));
    }

    #[test]
    fn they_keep_clear_of_the_moon_and_its_glow() {
        for seed in 0..500 {
            let m = moon(0.5, seed).expect("a full moon").place;
            for p in planets(seed, Some(m)) {
                assert!(apart(p.place, m) >= 0.32, "seed {seed}: {:?} by the moon at {m:?}", p.place);
            }
        }
    }

    #[test]
    fn the_brightest_is_venus_and_the_faintest_saturn() {
        let power = |k: Kind| {
            (0..200).map(|s| planets(s, None)).flatten().find(|p| p.kind == k).map(|p| p.brightness)
        };
        let (v, j, m, s) = (power(Kind::Venus), power(Kind::Jupiter), power(Kind::Mars), power(Kind::Saturn));
        let (v, j, m, s) = (v.unwrap(), j.unwrap(), m.unwrap(), s.unwrap());
        assert!(v > j && j > m && m > s, "{v} {j} {m} {s}");
    }

    #[test]
    fn the_star_of_bethlehem_has_its_own_place_for_each_screen_and_keeps_clear() {
        let mut places = std::collections::HashSet::new();
        let (mut left, mut right) = (false, false);
        for seed in 0..500 {
            let m = moon(0.5, seed).expect("a full moon").place;
            let at = star_place(seed);
            assert_eq!(at, star_place(seed), "seed {seed}: it moved");
            assert!((-0.36..=0.36).contains(&at[0]), "seed {seed}: x {}", at[0]);
            assert!((0.62..=0.84).contains(&at[1]), "seed {seed}: y {}", at[1]);
            assert!(apart(at, m) >= 0.32, "seed {seed}: {at:?} by the moon at {m:?}");
            for p in planets(seed, Some(m)) {
                assert!(apart(at, p.place) >= 0.15, "seed {seed}: {at:?} on a planet at {:?}", p.place);
            }
            places.insert((at[0].to_bits(), at[1].to_bits()));
            left |= at[0] < -0.2;
            right |= at[0] > 0.2;
        }
        assert!(places.len() >= 450, "only {} places in 500 screens", places.len());
        assert!(left && right, "it never reached both sides of the sky");
    }
}
