//! The Milky Way: one faint, broad band across the night sky, tilted and
//! placed from the screen's seed, brightest around the new moon and nearly
//! gone in the glare of a full one.

use crate::camera::stretch_unit;

/// Where the band lies, in the sky's own coordinates (see `sky_pos` in the
/// shader: x and y in screen heights, y up from the bottom).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MilkyWay {
    /// The band's direction, a unit vector.
    pub dir: [f32; 2],
    /// How far the band's centre line is from the middle of the sky, measured
    /// across the band, in screen heights.
    pub offset: f32,
    /// Where along the band it is brightest, in screen heights from the
    /// middle of the sky.
    pub core: f32,
    /// How bright it is, 0..1: less with a bright moon.
    pub strength: f32,
}

/// The band over a screen with `seed`; `moon_phase` is the moon's phase
/// (0 new, 0.5 full) when one hangs in the sky, or `None` for none.
pub fn milky_way(seed: u32, moon_phase: Option<f32>) -> MilkyWay {
    // Its own hashes, apart from the moon's and the meteors'.
    let unit = |salt: u32| stretch_unit(seed, 0, 0x7a6c_1d35 ^ salt);
    // Tilted 20 to 55 degrees from the horizontal, either way.
    let tilt = (20.0 + 35.0 * unit(1)).to_radians();
    let side = if unit(2) < 0.5 { -1.0 } else { 1.0 };
    let illumination = moon_phase
        .filter(|p| p.is_finite())
        .map_or(0.0, |p| 0.5 * (1.0 - (std::f32::consts::TAU * p).cos()));
    MilkyWay {
        dir: [tilt.cos() as f32, (side * tilt.sin()) as f32],
        offset: (0.3 * unit(3) - 0.15) as f32,
        core: (0.7 * unit(4) - 0.35) as f32,
        strength: 1.0 - 0.8 * illumination,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_band_is_the_same_every_night_and_differs_between_screens() {
        assert_eq!(milky_way(5, Some(0.1)).dir, milky_way(5, Some(0.6)).dir);
        assert_eq!(milky_way(5, Some(0.1)).offset, milky_way(5, None).offset);
        assert_eq!(milky_way(5, Some(0.1)).core, milky_way(5, Some(0.4)).core);
        assert_ne!(milky_way(5, None).dir, milky_way(6, None).dir);
    }

    #[test]
    fn it_is_tilted_a_unit_direction_and_near_the_middle() {
        for seed in 0..300 {
            let m = milky_way(seed, None);
            let len = m.dir[0].hypot(m.dir[1]);
            assert!((len - 1.0).abs() < 1e-5, "seed {seed}: {len}");
            let tilt = m.dir[1].abs().atan2(m.dir[0]).to_degrees();
            assert!((19.9..=55.1).contains(&tilt) && m.dir[0] > 0.0, "seed {seed}: tilt {tilt}");
            assert!(m.offset.abs() <= 0.151 && m.core.abs() <= 0.351, "seed {seed}: {m:?}");
        }
        // Both ways of leaning turn up.
        assert!((0..50).any(|s| milky_way(s, None).dir[1] > 0.0));
        assert!((0..50).any(|s| milky_way(s, None).dir[1] < 0.0));
    }

    #[test]
    fn a_bright_moon_dims_it() {
        let at = |p| milky_way(3, Some(p)).strength;
        assert_eq!(at(0.0), 1.0, "new moon");
        assert!((at(0.5) - 0.2).abs() < 1e-5, "full moon: {}", at(0.5));
        assert!(at(0.0) > at(0.25) && at(0.25) > at(0.5), "dims toward full");
        assert!((at(0.25) - at(0.75)).abs() < 1e-5, "waxing and waning alike");
        assert_eq!(milky_way(3, None).strength, 1.0, "no moon, full strength");
        assert_eq!(milky_way(3, Some(f32::NAN)).strength, 1.0);
    }
}
