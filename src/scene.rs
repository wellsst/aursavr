//! What the renderer draws: the parameters of one frame of the scene.

use crate::calendar::{occasion, Date};
use crate::fireworks::{fireworks_in, Burst, LANES};
use crate::meteor::{meteor, Meteor};
use crate::moon::{moon, Moon};
use crate::milkyway::{milky_way, MilkyWay};
use crate::planets::{planets, Planet, PLANETS};
use crate::satellite::{satellite, Satellite};
use crate::wildlife::{flock, loon, owl, sleigh, visitor, Flock, Loon, Visitor};
use crate::snow::{loop_clock, snowfall};
use crate::camera::{camera_offset, foreground_stretch, pan_offset, Stretch};
use crate::config::{Config, PaletteChoice};

/// The landscape along the bottom of the screen. The first three names are
/// kept from earlier versions so that saved configs still load.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Horizon {
    /// Rolling hills with scattered conifers.
    Pines,
    /// Two ranges of peaks in haze over low foothills.
    Mountains,
    /// An open snowfield under pale fells.
    Flat,
    /// Tall conifers crowding in from one side, a distant treeline beyond.
    Forest,
    /// A lake that faintly mirrors the sky, the aurora and its far shore.
    Lake,
}

impl Horizon {
    /// Every horizon, in the order the settings window lists them.
    pub const ALL: [Horizon; 5] =
        [Horizon::Pines, Horizon::Forest, Horizon::Lake, Horizon::Mountains, Horizon::Flat];
}

/// How much work the aurora renderer does (SPIKE: experimental).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Realism {
    /// The cheap per-column curtains.
    Efficient,
    /// Separate patches of aurora in a 3D sky.
    #[default]
    Realistic,
}

/// How the Realistic aurora moves across the sky. Efficient ignores it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Dance {
    /// A few slow, smooth, faint patches.
    #[default]
    Calm,
    /// Patches that each sweep, curl or pulse on their own.
    Rolling,
    /// Two faint patches idle through quiet spells; then a burst flares up
    /// across the sky and fades.
    Substorm,
}

/// How much the Realistic aurora may cost: more patches and finer rays for
/// more GPU. Efficient ignores it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Detail {
    /// One patch fewer than Standard, and soft rays with no fine ones.
    Light,
    #[default]
    Standard,
    /// One patch more than Standard, and a finer set of rays among them.
    Rich,
}

impl Detail {
    /// Every level, cheapest first.
    pub const ALL: [Detail; 3] = [Detail::Light, Detail::Standard, Detail::Rich];
}

/// How the foreground conifers are drawn in the Realistic look. Efficient
/// ignores it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TreeShape {
    /// Smooth, near-symmetric cones.
    Simple,
    /// Stepped, drooping boughs, ragged tips, and a mix of narrow and full
    /// trees.
    #[default]
    Natural,
}

impl TreeShape {
    /// Every shape, simplest first.
    pub const ALL: [TreeShape; 2] = [TreeShape::Simple, TreeShape::Natural];
}

/// How much the aurora lights the land in the Realistic look: a rim of its
/// colour along the near trees and mist at the base of each layer. Efficient
/// ignores it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TreeLight {
    /// Flat colour.
    Off,
    #[default]
    Soft,
    /// A stronger and a little wider rim, and thicker mist.
    Rich,
}

impl TreeLight {
    /// Every level, cheapest first.
    pub const ALL: [TreeLight; 3] = [TreeLight::Off, TreeLight::Soft, TreeLight::Rich];
}

/// Whether the scene follows the calendar (see [`decorate`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Occasions {
    #[default]
    Auto,
    Off,
}

impl Occasions {
    pub const ALL: [Occasions; 2] = [Occasions::Auto, Occasions::Off];
}

/// Everything the aurora shader needs to draw one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneParams {
    pub realism: Realism,
    pub dance: Dance,
    pub detail: Detail,
    pub tree_shape: TreeShape,
    pub tree_light: TreeLight,
    /// Seconds of animation time (already scaled by aurora speed).
    pub time: f32,
    /// Per-screen random seed; changes the curtain layout and stars.
    pub seed: u32,
    /// Aurora colours by height: [lower fringe, main body, upper fringe], linear 0..1.
    pub palette: [[f32; 3]; 3],
    /// Overall brightness multiplier, around 1.0.
    pub brightness: f32,
    /// Curtain strength and waviness, 0..1.
    pub intensity: f32,
    /// Fraction of the starfield shown, 0..1.
    pub star_density: f32,
    pub horizon: Horizon,
    /// Camera pan offset in screen heights (x, y).
    pub camera: [f32; 2],
    /// How far the viewpoint has travelled along the landscape, in screen
    /// heights of the nearest ground (see [`pan_offset`]).
    pub pan: f32,
    /// The near land's place on the ground: it holds still on the stretch at
    /// offset `near_from` (screen heights) and fades to the one at `near_to`
    /// as `near_fade` goes from 0 to 1 (see [`foreground_stretch`]).
    pub near_from: f32,
    pub near_to: f32,
    pub near_fade: f32,
    /// The cabin and its window, 0 (no cabin) to 1.
    pub window: f32,
    /// The share of the fairy lights that are lit, 0 to 1.
    pub lights: f32,
    /// The Christmas village's second cabin, 0 (not there) to 1: how brightly
    /// its windows shine. It stands only where the first cabin does.
    pub village: f32,
    /// The Star of Bethlehem in the sky, 0 (not there) to 1: how brightly it
    /// shines.
    pub bethlehem: f32,
    /// The day's festival: the lights' colours, the window's picture, what
    /// drifts by (see `festivals`).
    pub festival: crate::festivals::Look,
    /// The shooting star in flight, if any.
    pub meteor: Option<Meteor>,
    /// The firework bursts showing now.
    pub bursts: [Option<Burst>; LANES],
    /// How much snow lies on the ground, 0..1.
    pub snow: f32,
    /// How many of the fireflies are out, 0..1.
    pub fireflies: f32,
    /// How far into Halloween it is, 0..1.
    pub halloween: f32,
    /// How heavily it is snowing, 0..1.
    pub snowfall: f32,
    /// Where the flakes' and fireflies' loop is, 0..1.
    pub loop_clock: f32,
    /// How the moon looks beyond its phase (see [`add_moon_look`]).
    pub moon_look: crate::moon::MoonLook,
    /// A flying saucer, on the odd surprising day (see [`crate::surprise`]).
    pub ufo: Option<crate::surprise::Ufo>,
    /// The moon, if one shows (see [`add_moon`]).
    pub moon: Option<Moon>,
    /// The flock of geese crossing the sky, if there is one (see
    /// [`add_wildlife`]).
    pub flock: Option<Flock>,
    /// The fox or deer on the near ground, if there is one.
    pub visitor: Option<Visitor>,
    /// The loon on the lake, if there is one.
    pub loon: Option<Loon>,
    /// The planets among the stars, if they are out.
    pub planets: Option<[Planet; PLANETS]>,
    /// The satellite crossing the sky, if there is one.
    pub satellite: Option<Satellite>,
    /// The Milky Way, if it is out.
    pub milky_way: Option<MilkyWay>,
}

// Preset palettes, [lower fringe, main curtain body, upper fringe].
// These are *linear* colours: the shader adds them up, tone maps, and only
// then gamma-encodes. Custom colours from the config are sRGB swatches,
// decoded to linear in `palette_colors`.
const CLASSIC: [[f32; 3]; 3] = [
    [0.30, 1.00, 0.30], // lower fringe: bright green
    [0.10, 0.80, 0.50], // body: teal-green
    [0.60, 0.15, 0.80], // upper fringe: purple/magenta
];
const ALL_GREEN: [[f32; 3]; 3] = [
    [0.45, 1.00, 0.25], // lower fringe: yellow-green
    [0.12, 0.85, 0.30], // body: green
    [0.05, 0.55, 0.35], // upper fringe: deep green
];
const BLUE_TEAL: [[f32; 3]; 3] = [
    [0.15, 0.90, 0.95], // lower fringe: cyan
    [0.05, 0.65, 0.70], // body: teal
    [0.10, 0.20, 0.85], // upper fringe: deep blue
];

fn palette_colors(choice: PaletteChoice) -> [[f32; 3]; 3] {
    match choice {
        PaletteChoice::Classic => CLASSIC,
        PaletteChoice::AllGreen => ALL_GREEN,
        PaletteChoice::BlueTeal => BLUE_TEAL,
        // The user's swatch is sRGB-encoded; the shader sums colours in linear
        // light (and encodes with gamma 2.2), so decode with the same 2.2.
        PaletteChoice::Custom(c) => c.map(|rgb| rgb.map(|v| (f32::from(v) / 255.0).powf(2.2))),
    }
}

/// Animation seconds are wrapped at one day so the f32 handed to the shader
/// stays small enough to keep its precision. Noise is not periodic, so the
/// scene jumps once, roughly every 24 hours of uptime at speed 1.
const TIME_WRAP: f64 = 86_400.0;

/// Builds the parameters for one frame from a config.
///
/// `t` is wall-clock seconds since start; it is scaled by `cfg.speed` and
/// wrapped at [`TIME_WRAP`] in f64 before narrowing to f32. The config is
/// clamped first, so any `Config` is safe to pass.
pub fn scene_params(cfg: &Config, t: f32, seed: u32) -> SceneParams {
    let cfg = (*cfg).clamped();
    let t = if t.is_finite() { f64::from(t) } else { 0.0 };
    let mut time = (t * f64::from(cfg.speed)).rem_euclid(TIME_WRAP) as f32;
    if time >= TIME_WRAP as f32 {
        // Narrowing to f32 can round a value just under the wrap up to it.
        time = 0.0;
    }
    let (camera, pan, near) = if cfg.camera_enabled {
        (
            camera_offset(t as f32, cfg.camera_speed, seed),
            pan_offset(t as f32, cfg.camera_speed, seed),
            foreground_stretch(t as f32, cfg.camera_speed, seed),
        )
    } else {
        ([0.0, 0.0], 0.0, Stretch { from: 0.0, to: 0.0, fade: 0.0 })
    };
    SceneParams {
        realism: cfg.realism,
        dance: cfg.dance,
        detail: cfg.detail,
        tree_shape: cfg.tree_shape,
        tree_light: cfg.tree_light,
        time,
        seed,
        palette: palette_colors(cfg.palette),
        brightness: cfg.brightness,
        intensity: cfg.intensity,
        star_density: cfg.star_density,
        horizon: cfg.horizon,
        camera,
        pan,
        near_from: near.from,
        near_to: near.to,
        near_fade: near.fade,
        window: 0.0,
        lights: 0.0,
        village: 0.0,
        bethlehem: 0.0,
        festival: crate::festivals::Look::NONE,
        meteor: None,
        bursts: [None; LANES],
        snow: 0.0,
        fireflies: 0.0,
        halloween: 0.0,
        snowfall: 0.0,
        loop_clock: 0.0,
        moon: None,
        moon_look: crate::moon::MoonLook::PLAIN,
        ufo: None,
        flock: None,
        visitor: None,
        loon: None,
        planets: None,
        satellite: None,
        milky_way: None,
    }
}

/// Add what the day calls for to `p`, at wall-clock time `t` seconds (not
/// scaled by the aurora's speed). Only the Realistic look is decorated.
pub fn decorate(p: &mut SceneParams, occasions: Occasions, date: Option<Date>, t: f32) {
    let (Occasions::Auto, Some(date), Realism::Realistic) = (occasions, date, p.realism) else {
        return;
    };
    let today = occasion(date);
    p.window = today.window;
    p.lights = today.lights;
    p.village = today.village;
    p.bethlehem = today.bethlehem;
    p.festival = today.festival;
    // (A flying sleigh keeps its place when the wildlife is let out: see
    // add_wildlife.)
    p.flock = sleigh(t, today.sleigh_per_hour, p.seed);
    p.meteor = meteor(t, today.meteors_per_minute, p.seed);
    p.bursts = fireworks_in(t, today.fireworks_per_minute, today.burst_radius, p.seed, today.firework_palette);
    p.snow = today.snow;
    p.fireflies = today.fireflies;
    p.halloween = today.halloween;
    // On a day with nothing going on, now and then something odd.
    let quiet = today.window == 0.0
        && today.lights == 0.0
        && today.village == 0.0
        && today.snow == 0.0
        && today.halloween == 0.0
        && today.festival == crate::festivals::Look::NONE;
    if crate::surprise::open_to_surprises(date, quiet) {
        let odd = crate::surprise::surprise(date, t, p.seed);
        p.meteor = odd.meteor.or(p.meteor);
        p.satellite = odd.plane;
        p.ufo = odd.ufo;
        p.moon_look.ring = odd.ring;
        if odd.lanterns > 0.0 && p.festival.drift.is_none() {
            p.festival.drift = Some(crate::festivals::Drift {
                shape: crate::festivals::DriftShape::Lantern,
                amount: odd.lanterns,
                colour: Some([1.0, 0.62, 0.3]),
                rising: true,
            });
        }
    }
    if today.snow > 0.0 {
        p.snowfall = snowfall(t);
    }
    if today.snow > 0.0 || today.fireflies > 0.0 || today.halloween > 0.0 || today.festival.drift.is_some() {
        p.loop_clock = loop_clock(t);
    }
}

/// Hang the moon in the sky when `on` and its `phase` (0 new, 0.5 full) is
/// known and shows. Like [`decorate`], only the Realistic look gets it; but
/// it is no occasion, so it does not follow the occasions setting.
pub fn add_moon(p: &mut SceneParams, on: bool, phase: Option<f32>) {
    p.moon = match (on, phase, p.realism) {
        (true, Some(phase), Realism::Realistic) => moon(phase, p.seed),
        _ => None,
    };
}

/// Give the moon the look the day calls for (red in an eclipse, golden at the
/// harvest, and so on). It goes with the moon setting, not the occasions one.
pub fn add_moon_look(p: &mut SceneParams, on: bool, date: Option<Date>) {
    // (A surprise may have put a ring round it: see `decorate`.)
    let ring = p.moon_look.ring;
    p.moon_look = match (on, date, p.realism) {
        (true, Some(date), Realism::Realistic) => crate::moon::MoonLook { ring, ..crate::moon::look(date) },
        _ => crate::moon::MoonLook::PLAIN,
    };
}

/// Put the planets among the stars when `on`. They keep clear of the place
/// the moon hangs in whether it shows tonight or not, so they never move as
/// it comes and goes. Like [`decorate`], only the Realistic look gets them;
/// but they are no occasion, so they do not follow the occasions setting.
pub fn add_planets(p: &mut SceneParams, on: bool) {
    p.planets = match (on, p.realism) {
        (true, Realism::Realistic) => Some(planets(p.seed, Some(crate::moon::place(p.seed)))),
        _ => None,
    };
}

/// Satellite passes an hour.
const SATELLITES_PER_HOUR: f32 = 4.0;

/// Let a satellite cross the sky at wall-clock time `t` when `on` (now and
/// then; see [`satellite`]). Only the Realistic look draws it, and it is no
/// occasion.
pub fn add_satellites(p: &mut SceneParams, on: bool, t: f32) {
    // (An aeroplane, if a surprise sent one, has the point to itself.)
    p.satellite = match (on, p.realism) {
        (true, Realism::Realistic) => p.satellite.or_else(|| satellite(t, SATELLITES_PER_HOUR, p.seed)),
        _ => None,
    };
}

/// Lay the Milky Way across the sky when `on`, after the moon, whose phase
/// dims it. Only the Realistic look draws it.
pub fn add_milky_way(p: &mut SceneParams, on: bool) {
    p.milky_way = match (on, p.realism) {
        (true, Realism::Realistic) => Some(milky_way(p.seed, p.moon.map(|m| m.phase))),
        _ => None,
    };
}

/// Let the wildlife out when `on`: at wall-clock time `t` seconds, as often
/// as `date` calls for (see `calendar::Occasion::geese_per_hour`). Like
/// [`decorate`], only the Realistic look gets it; but it is no occasion, so it
/// does not follow the occasions setting.
pub fn add_wildlife(p: &mut SceneParams, on: bool, date: Option<Date>, t: f32) {
    // Father Christmas's sleigh is an occasion (see `decorate`), not
    // wildlife: it flies whether this is on or not, and nothing flies with it.
    let sleigh = p.flock.filter(|f| f.sleigh);
    (p.flock, p.visitor, p.loon) = (sleigh, None, None);
    if !(on && p.realism == Realism::Realistic) {
        return;
    }
    // Geese by the season (and only with a date); an owl at any time of year,
    // never in the same moment as geese.
    let geese = date.and_then(|date| flock(t, occasion(date).geese_per_hour, p.seed));
    p.flock = sleigh.or(geese).or_else(|| owl(t, OWLS_PER_HOUR, p.seed).map(Flock::from));
    // A festival's guest (the Easter rabbit, the Thanksgiving turkey) has the
    // ground first.
    let guest = date
        .and_then(|date| occasion(date).festival.guest)
        .and_then(|g| crate::wildlife::guest(t, g.per_hour, p.seed, g.beast));
    p.visitor = guest.or_else(|| visitor(t, VISITORS_PER_HOUR, p.seed));
    // A loon needs a lake, and the ice off it (so a date to say so).
    if let (Horizon::Lake, Some(date)) = (p.horizon, date) {
        p.loon = loon(t, occasion(date).loons_per_hour, p.seed);
    }
}

/// How often, on average, an owl glides over and a fox or deer walks across:
/// rarely, so that each is a small event.
const OWLS_PER_HOUR: f32 = 1.0;
const VISITORS_PER_HOUR: f32 = 1.5;

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> Config {
        Config::default()
    }

    #[test]
    fn scene_params_alone_has_no_occasion() {
        let p = scene_params(&cfg(), 500.0, 1);
        assert_eq!((p.window, p.lights, p.meteor), (0.0, 0.0, None));
    }

    #[test]
    fn the_moon_shows_when_on_known_visible_and_realistic() {
        let with = |on, phase, realism| {
            let mut p = scene_params(&Config { realism, ..cfg() }, 0.0, 4);
            add_moon(&mut p, on, phase);
            p.moon
        };
        let real = Realism::Realistic;
        assert_eq!(with(true, Some(0.5), real).map(|m| m.phase), Some(0.5));
        assert_eq!(with(false, Some(0.5), real), None, "switched off");
        assert_eq!(with(true, None, real), None, "no date");
        assert_eq!(with(true, Some(0.0), real), None, "new moon");
        assert_eq!(with(true, Some(0.5), Realism::Efficient), None, "Efficient draws none");
        // It is not an occasion: occasions off does not take it away.
        let mut p = scene_params(&Config { occasions: Occasions::Off, ..cfg() }, 0.0, 4);
        add_moon(&mut p, true, Some(0.5));
        assert!(p.moon.is_some());
    }

    #[test]
    fn wildlife_shows_when_on_in_season_and_realistic() {
        let april = Some(Date::md(4, 5));
        // Whether geese (not the owl, who flies all year) are in the sky at
        // any of 2000 moments over a day.
        let seen = |on, date, realism, occasions| {
            (0..2000).any(|i| {
                let mut p = scene_params(&Config { realism, occasions, ..cfg() }, 0.0, 4);
                add_wildlife(&mut p, on, date, i as f32 * 43.0);
                p.flock.is_some_and(|f| !f.owl)
            })
        };
        let (real, auto) = (Realism::Realistic, Occasions::Auto);
        assert!(seen(true, april, real, auto));
        assert!(!seen(false, april, real, auto), "switched off");
        assert!(!seen(true, None, real, auto), "no date");
        assert!(!seen(true, Some(Date::md(1, 15)), real, auto), "out of season");
        assert!(!seen(true, april, Realism::Efficient, auto), "Efficient draws none");
        // It is no occasion: occasions off does not take it away.
        assert!(seen(true, april, real, Occasions::Off));
    }

    #[test]
    fn satellites_cross_when_on_and_realistic_and_only_sometimes() {
        let with = |on, realism, t: f32| {
            let mut p = scene_params(&Config { realism, ..cfg() }, 0.0, 5);
            add_satellites(&mut p, on, t);
            p.satellite
        };
        let real = Realism::Realistic;
        let times: Vec<f32> = (0..2000).map(|i| i as f32 * 7.0).collect();
        let seen = times.iter().filter(|&&t| with(true, real, t).is_some()).count();
        // 4 passes an hour of about 75 s each: about 8% of the time.
        assert!((60..=300).contains(&seen), "{seen} of 2000 moments");
        assert!(times.iter().all(|&t| with(false, real, t).is_none()), "switched off");
        assert!(times.iter().all(|&t| with(true, Realism::Efficient, t).is_none()), "Efficient draws none");
    }

    #[test]
    fn the_milky_way_shows_when_on_and_realistic_and_the_moon_dims_it() {
        let with = |on, realism, phase: Option<f32>| {
            let mut p = scene_params(&Config { realism, ..cfg() }, 0.0, 3);
            add_moon(&mut p, true, phase);
            add_milky_way(&mut p, on);
            p.milky_way
        };
        let real = Realism::Realistic;
        let new = with(true, real, Some(0.0)).expect("a Milky Way");
        let full = with(true, real, Some(0.5)).expect("a Milky Way");
        assert!(full.strength < new.strength * 0.3, "{} against {}", full.strength, new.strength);
        assert_eq!((full.dir, full.offset, full.core), (new.dir, new.offset, new.core), "it must not move");
        assert_eq!(with(true, real, None).map(|m| m.strength), Some(1.0), "no moon: full strength");
        assert!(with(false, real, Some(0.0)).is_none(), "switched off");
        assert!(with(true, Realism::Efficient, Some(0.0)).is_none(), "Efficient draws none");
    }

    #[test]
    fn planets_show_when_on_and_realistic_and_keep_clear_of_the_moon() {
        let with = |on, realism, moon: Option<f32>| {
            let mut p = scene_params(&Config { realism, ..cfg() }, 0.0, 4);
            add_moon(&mut p, true, moon);
            add_planets(&mut p, on);
            p
        };
        let real = Realism::Realistic;
        assert!(with(true, real, None).planets.is_some());
        assert!(with(false, real, None).planets.is_none(), "switched off");
        assert!(with(true, Realism::Efficient, None).planets.is_none(), "Efficient draws none");
        // No date is needed, and the moon does not matter to whether they show.
        for seed in 0..100 {
            let mut p = scene_params(&cfg(), 0.0, seed);
            p.realism = real;
            add_moon(&mut p, true, Some(0.5));
            add_planets(&mut p, true);
            let (m, ps) = (p.moon.expect("a moon").place, p.planets.expect("planets"));
            for planet in ps {
                let d = ((planet.place[0] - m[0]) * 1.5).hypot(planet.place[1] - m[1]);
                assert!(d >= 0.32, "seed {seed}: {d} from the moon");
            }
        }
    }

    #[test]
    fn the_planets_stay_put_whether_the_moon_shows_or_not() {
        // A new moon, a full one and no moon at all (or the setting off): the
        // planets never jump as the moon comes and goes.
        for seed in 0..200 {
            let planets_with = |moon_on, phase: Option<f32>| {
                let mut p = scene_params(&cfg(), 0.0, seed);
                p.realism = Realism::Realistic;
                add_moon(&mut p, moon_on, phase);
                add_planets(&mut p, true);
                p.planets
            };
            let full = planets_with(true, Some(0.5));
            assert_eq!(planets_with(true, Some(0.0)), full, "seed {seed}: new moon");
            assert_eq!(planets_with(true, None), full, "seed {seed}: no phase");
            assert_eq!(planets_with(false, Some(0.5)), full, "seed {seed}: moon off");
        }
    }

    #[test]
    fn an_owl_flies_all_year_and_never_with_geese() {
        let summer = Some(Date::md(7, 15));
        let april = Some(Date::md(4, 5));
        let day = |on, date, realism| {
            (0..2000)
                .map(|i| {
                    let mut p = scene_params(&Config { realism, ..cfg() }, 0.0, 4);
                    add_wildlife(&mut p, on, date, i as f32 * 43.0);
                    p.flock
                })
                .collect::<Vec<_>>()
        };
        let real = Realism::Realistic;
        let owls = |flocks: &[Option<Flock>]| flocks.iter().flatten().filter(|f| f.owl).count();
        assert!(owls(&day(true, summer, real)) > 0, "no owl in summer");
        assert!(owls(&day(true, None, real)) > 0, "an owl needs no date");
        assert_eq!(owls(&day(false, summer, real)), 0, "switched off");
        assert_eq!(owls(&day(true, summer, Realism::Efficient)), 0, "Efficient draws none");
        // An owl is one bird; a flock of geese is never an owl.
        for f in day(true, april, real).into_iter().flatten() {
            assert_eq!(f.owl, f.count == 1, "{f:?}");
        }
    }

    #[test]
    fn a_loon_floats_only_on_a_lake_in_season_when_wildlife_is_on_and_realistic() {
        let seen = |on, date, realism, horizon| {
            (0..2000).any(|i| {
                let mut p = scene_params(&Config { realism, horizon, ..cfg() }, 0.0, 4);
                add_wildlife(&mut p, on, date, i as f32 * 43.0);
                p.loon.is_some()
            })
        };
        let (real, july) = (Realism::Realistic, Some(Date::md(7, 15)));
        assert!(seen(true, july, real, Horizon::Lake));
        assert!(!seen(false, july, real, Horizon::Lake), "switched off");
        assert!(!seen(true, None, real, Horizon::Lake), "no date, no season");
        assert!(!seen(true, Some(Date::md(1, 15)), real, Horizon::Lake), "frozen");
        assert!(!seen(true, july, Realism::Efficient, Horizon::Lake), "Efficient draws none");
        for horizon in [Horizon::Pines, Horizon::Mountains, Horizon::Flat, Horizon::Forest] {
            assert!(!seen(true, july, real, horizon), "{horizon:?} has no water");
        }
    }

    #[test]
    fn a_fox_or_deer_walks_when_wildlife_is_on_and_realistic() {
        let seen = |on, date, realism| {
            (0..2000).any(|i| {
                let mut p = scene_params(&Config { realism, ..cfg() }, 0.0, 4);
                add_wildlife(&mut p, on, date, i as f32 * 43.0);
                p.visitor.is_some()
            })
        };
        let (real, july) = (Realism::Realistic, Some(Date::md(7, 15)));
        assert!(seen(true, july, real));
        assert!(seen(true, None, real), "a walker needs no date");
        assert!(!seen(false, july, real), "switched off");
        assert!(!seen(true, july, Realism::Efficient), "Efficient draws none");
    }

    #[test]
    fn the_sleigh_flies_on_christmas_eve_with_occasions_on_whether_or_not_wildlife_is() {
        let seen = |date: Option<Date>, occasions, wildlife, realism| {
            (0..2000).any(|i| {
                let t = i as f32 * 43.0;
                let mut p = scene_params(&Config { realism, occasions, ..cfg() }, 0.0, 4);
                decorate(&mut p, occasions, date, t);
                add_wildlife(&mut p, wildlife, date, t);
                p.flock.is_some_and(|f| f.sleigh)
            })
        };
        let (eve, real, auto) = (Some(Date::md(12, 24)), Realism::Realistic, Occasions::Auto);
        assert!(seen(eve, auto, true, real));
        assert!(seen(eve, auto, false, real), "the wildlife switch is not the sleigh's");
        assert!(!seen(Some(Date::md(12, 10)), auto, true, real), "not before the 22nd");
        assert!(seen(Some(Date::md(12, 31)), auto, true, real), "still flying on New Year's Eve");
        assert!(!seen(Some(Date::md(1, 10)), auto, true, real), "gone after Twelfth Night");
        assert!(!seen(eve, Occasions::Off, true, real), "occasions off");
        assert!(!seen(None, auto, true, real), "no date");
        assert!(!seen(eve, auto, true, Realism::Efficient), "Efficient draws none");
    }

    #[test]
    fn nothing_else_flies_with_the_sleigh() {
        let eve = Some(Date::md(12, 24));
        for i in 0..2000 {
            let t = i as f32 * 7.0;
            let mut p = scene_params(&Config { realism: Realism::Realistic, ..cfg() }, 0.0, 4);
            decorate(&mut p, Occasions::Auto, eve, t);
            let flying = p.flock.is_some();
            add_wildlife(&mut p, true, eve, t);
            if flying {
                assert!(p.flock.is_some_and(|f| f.sleigh), "t {t}: the sleigh was pushed out");
            }
        }
    }

    #[test]
    fn the_star_of_bethlehem_follows_the_calendar_and_is_realistic_only() {
        let star = |realism, occasions, month, day| {
            let mut p = scene_params(&Config { realism, ..cfg() }, 0.0, 1);
            decorate(&mut p, occasions, Some(Date::md(month, day)), 0.0);
            p.bethlehem
        };
        let (real, auto) = (Realism::Realistic, Occasions::Auto);
        assert_eq!(star(real, auto, 12, 10), 0.0);
        assert!(star(real, auto, 12, 25) > 0.0);
        assert_eq!(star(real, Occasions::Off, 12, 25), 0.0, "occasions off");
        assert_eq!(star(Realism::Efficient, auto, 12, 25), 0.0, "Efficient draws none");
    }

    #[test]
    fn decorate_only_when_auto_dated_and_realistic() {
        let christmas = Some(Date::md(12, 25));
        let plain = scene_params(&cfg(), 0.0, 1);
        let dressed = |realism, occasions, date| {
            let mut p = scene_params(&Config { realism, ..cfg() }, 0.0, 1);
            decorate(&mut p, occasions, date, 0.0);
            p
        };
        let on = dressed(Realism::Realistic, Occasions::Auto, christmas);
        assert_eq!((on.window, on.lights, on.village), (1.0, 1.0, 1.0));
        for off in [
            dressed(Realism::Realistic, Occasions::Off, christmas),
            dressed(Realism::Realistic, Occasions::Auto, None),
        ] {
            assert_eq!(off, plain);
        }
        let efficient = dressed(Realism::Efficient, Occasions::Auto, christmas);
        assert_eq!((efficient.window, efficient.lights, efficient.meteor), (0.0, 0.0, None));
        assert_eq!(efficient.village, 0.0);
    }

    #[test]
    fn decorate_dresses_the_cabin_for_a_festival_and_colours_its_fireworks() {
        use crate::festivals::{FireworkPalette, Motif, Palette};
        let dressed = |date: Date, t: f32| {
            let mut p = scene_params(&cfg(), 0.0, 1);
            p.realism = Realism::Realistic;
            decorate(&mut p, Occasions::Auto, Some(date), t);
            p
        };
        let valentine = dressed(Date::md(2, 14), 0.0);
        assert_eq!((valentine.festival.motif, valentine.festival.palette), (Motif::Heart, Palette::Pink));
        assert!(valentine.window > 0.5 && valentine.lights > 0.5);
        // Fourth of July bursts are red, white or blue and nothing else.
        let allowed = FireworkPalette::Tricolour.colours();
        let mut seen = 0;
        for i in 0..600 {
            for b in dressed(Date::md(7, 4), i as f32 * 0.5).bursts.into_iter().flatten() {
                assert!(allowed.contains(&b.color), "{:?}", b.color);
                seen += 1;
            }
        }
        assert!(seen > 50, "only {seen} bursts on the Fourth");
        // A day with no festival is undressed.
        assert_eq!(dressed(Date::md(9, 10), 0.0).festival, crate::festivals::Look::NONE);
    }

    #[test]
    fn decorate_builds_the_village_after_the_20th_of_december() {
        let at = |month, day| {
            let mut p = scene_params(&cfg(), 0.0, 1);
            p.realism = Realism::Realistic;
            decorate(&mut p, Occasions::Auto, Some(Date::md(month, day)), 0.0);
            p.village
        };
        assert_eq!((at(12, 19), at(12, 20), at(12, 25)), (0.0, 0.2, 1.0));
        assert!(at(1, 16) > 0.0 && at(1, 19) == 0.0);
    }

    #[test]
    fn decorate_sets_off_fireworks_only_around_new_year() {
        let shown = |month, day, occasions| {
            (0..600)
                .filter(|&i| {
                    let mut p = scene_params(&cfg(), 0.0, 1);
                    p.realism = Realism::Realistic;
                    decorate(&mut p, occasions, Some(Date::md(month, day)), i as f32 * 0.5);
                    p.bursts.iter().any(Option::is_some)
                })
                .count()
        };
        assert!(shown(12, 31, Occasions::Auto) > 100);
        assert!(shown(1, 1, Occasions::Auto) > 100);
        assert_eq!(shown(6, 15, Occasions::Auto), 0);
        assert_eq!(shown(12, 31, Occasions::Off), 0);
    }

    #[test]
    fn decorate_brings_snow_in_winter_only() {
        let at = |month, day, occasions, t| {
            let mut p = scene_params(&cfg(), 0.0, 1);
            p.realism = Realism::Realistic;
            decorate(&mut p, occasions, Some(Date::md(month, day)), t);
            (p.snow, p.snowfall, p.loop_clock)
        };
        let snowing = |month, day| (0..900).any(|t| at(month, day, Occasions::Auto, t as f32).1 > 0.5);
        assert_eq!(at(1, 10, Occasions::Auto, 0.0).0, 1.0);
        assert!(snowing(1, 10) && !snowing(6, 15));
        assert!(at(1, 10, Occasions::Auto, 150.0).2 > 0.2, "the flakes do not move");
        assert_eq!(at(1, 10, Occasions::Off, 300.0), (0.0, 0.0, 0.0));
        assert_eq!(at(4, 15, Occasions::Auto, 300.0), (0.0, 0.0, 0.0));
    }

    #[test]
    fn decorate_lets_fireflies_out_in_summer_only() {
        let at = |month, day, occasions, t| {
            let mut p = scene_params(&cfg(), 0.0, 1);
            p.realism = Realism::Realistic;
            decorate(&mut p, occasions, Some(Date::md(month, day)), t);
            (p.fireflies, p.loop_clock)
        };
        assert_eq!(at(7, 10, Occasions::Auto, 150.0), (1.0, 0.25));
        assert_eq!(at(7, 10, Occasions::Off, 150.0), (0.0, 0.0));
        assert_eq!(at(5, 20, Occasions::Auto, 150.0), (0.0, 0.0));
    }

    #[test]
    fn decorate_dresses_the_cabin_for_halloween() {
        let at = |month, day, occasions| {
            let mut p = scene_params(&cfg(), 0.0, 1);
            p.realism = Realism::Realistic;
            decorate(&mut p, occasions, Some(Date::md(month, day)), 150.0);
            (p.halloween, p.window > 0.0, p.loop_clock)
        };
        assert_eq!(at(10, 31, Occasions::Auto), (1.0, true, 0.25));
        assert_eq!(at(10, 31, Occasions::Off), (0.0, false, 0.0));
        assert_eq!(at(9, 10, Occasions::Auto), (0.0, false, 0.0));
    }

    #[test]
    fn decorate_lets_the_odd_surprise_through_on_a_quiet_day_only() {
        // Sweep a quiet September and some seconds of each day for what
        // `decorate` lets through, and check the plumbing it promises.
        let (mut plane, mut kept, mut ufo, mut ring, mut lanterns) = (0, 0, 0, 0, 0);
        for day in 1..=30u8 {
            // (A day with an occasion in it has no surprises: leave those out.)
            let today = occasion(Date::md(9, day).in_year(2027));
            if today.window > 0.0 || today.festival != crate::festivals::Look::NONE {
                continue;
            }
            for step in 0..96 {
                let t = step as f32 * 90.0;
                let mut p = scene_params(&cfg(), t, 3);
                p.realism = Realism::Realistic;
                decorate(&mut p, Occasions::Auto, Some(Date::md(9, day).in_year(2027)), t);
                add_satellites(&mut p, true, t);
                add_moon(&mut p, true, Some(0.5));
                add_moon_look(&mut p, true, Some(Date::md(9, day).in_year(2027)));
                // An aeroplane that a surprise sent has the point to itself.
                let sent = crate::surprise::surprise(Date::md(9, day).in_year(2027), t, 3).plane;
                if sent.is_some() {
                    plane += 1;
                    kept += usize::from(p.satellite == sent);
                }
                ufo += usize::from(p.ufo.is_some());
                ring += usize::from(p.moon_look.ring > 0.0);
                // With the occasions off, or in Efficient, nothing odd.
                let mut off = scene_params(&cfg(), t, 3);
                off.realism = Realism::Realistic;
                decorate(&mut off, Occasions::Off, Some(Date::md(9, day).in_year(2027)), t);
                assert!(off.ufo.is_none() && off.festival.drift.is_none() && off.moon_look.ring == 0.0);
            }
        }
        // Lanterns stay up all day, so a sample a day finds them.
        for n in 0..300 {
            let date = crate::festivals::from_days(crate::festivals::days(2027, 1, 1) + n);
            let mut p = scene_params(&cfg(), 100.0, 3);
            p.realism = Realism::Realistic;
            decorate(&mut p, Occasions::Auto, Some(date), 100.0);
            let today = occasion(date);
            if today.window == 0.0 && today.festival == crate::festivals::Look::NONE {
                lanterns += usize::from(p.festival.drift.is_some());
            }
        }
        assert!(plane > 0 && kept == plane && ufo > 0 && ring > 0 && lanterns > 0,
            "planes {plane}, kept {kept}, ufo {ufo}, ring {ring}, lanterns {lanterns}");
        // A day with a festival is left to it.
        let mut p = scene_params(&cfg(), 100.0, 3);
        p.realism = Realism::Realistic;
        decorate(&mut p, Occasions::Auto, Some(Date::md(12, 25).in_year(2027)), 100.0);
        assert!(p.ufo.is_none() && p.moon_look.ring == 0.0);
    }

    #[test]
    fn a_festivals_guest_calls_by_and_has_the_ground_first() {
        use crate::wildlife::Beast;
        let seen = |month, day| {
            let date = Date::md(month, day).in_year(2027);
            (0..2400)
                .filter_map(|i| {
                    let t = i as f32 * 6.0;
                    let mut p = scene_params(&cfg(), t, 4);
                    p.realism = Realism::Realistic;
                    add_wildlife(&mut p, true, Some(date), t);
                    p.visitor.map(|v| v.beast)
                })
                .collect::<Vec<_>>()
        };
        assert!(seen(3, 27).contains(&Beast::Rabbit), "no Easter rabbit in four hours");
        assert!(seen(11, 25).contains(&Beast::Turkey), "no Thanksgiving turkey in four hours");
        assert!(!seen(8, 10).iter().any(|b| matches!(b, Beast::Rabbit | Beast::Turkey)));
    }

    #[test]
    fn decorate_flies_meteors() {
        let mut flown = 0;
        for i in 0..3000 {
            let mut p = scene_params(&cfg(), 0.0, 1);
            decorate(&mut p, Occasions::Auto, Some(Date::md(8, 12)), i as f32 * 0.2);
            flown += usize::from(p.meteor.is_some());
        }
        assert!(flown > 0, "no meteor in ten minutes of the Perseids");
    }

    #[test]
    fn camera_off_gives_zero() {
        let c = Config { camera_enabled: false, ..cfg() };
        assert_eq!(scene_params(&c, 500.0, 1).camera, [0.0, 0.0]);
        assert_eq!(scene_params(&c, 500.0, 1).pan, 0.0);
    }

    #[test]
    fn camera_on_moves() {
        let c = Config { camera_enabled: true, ..cfg() };
        assert_ne!(scene_params(&c, 500.0, 1).camera, [0.0, 0.0]);
        assert_ne!(scene_params(&c, 500.0, 1).pan, 0.0);
        assert_ne!(scene_params(&c, 500.0, 1).pan, scene_params(&c, 560.0, 1).pan);
    }

    #[test]
    fn camera_speed_zero_gives_zero() {
        let c = Config { camera_speed: 0.0, ..cfg() };
        assert_eq!(scene_params(&c, 500.0, 1).camera, [0.0, 0.0]);
        assert_eq!(scene_params(&c, 500.0, 1).pan, 0.0);
    }

    #[test]
    fn camera_off_holds_the_foreground_still() {
        let c = Config { camera_enabled: false, ..cfg() };
        let p = scene_params(&c, 500.0, 1);
        assert_eq!((p.near_from, p.near_to, p.near_fade), (0.0, 0.0, 0.0));
    }

    #[test]
    fn camera_speed_zero_holds_the_foreground_still() {
        let c = Config { camera_speed: 0.0, ..cfg() };
        let p = scene_params(&c, 500.0, 1);
        assert_eq!((p.near_from, p.near_to, p.near_fade), (0.0, 0.0, 0.0));
    }

    #[test]
    fn camera_on_dissolves_eventually() {
        let c = cfg();
        let first = scene_params(&c, 0.0, 1);
        assert_eq!((first.near_from, first.near_fade), (0.0, 0.0));
        assert!(
            (0..2000).any(|t| scene_params(&c, t as f32, 1).near_fade > 0.0),
            "no dissolve in 2000 s"
        );
    }

    #[test]
    fn tree_settings_map_through_and_default_to_natural_and_soft() {
        assert_eq!((cfg().tree_shape, cfg().tree_light), (TreeShape::Natural, TreeLight::Soft));
        for (s, l) in [(TreeShape::Simple, TreeLight::Off), (TreeShape::Natural, TreeLight::Rich)] {
            let c = Config { tree_shape: s, tree_light: l, ..cfg() };
            let p = scene_params(&c, 0.0, 1);
            assert_eq!((p.tree_shape, p.tree_light), (s, l));
        }
    }

    #[test]
    fn every_detail_maps_through_and_standard_is_the_default() {
        assert_eq!(cfg().detail, Detail::Standard);
        for d in Detail::ALL {
            let c = Config { detail: d, ..cfg() };
            assert_eq!(scene_params(&c, 0.0, 1).detail, d);
        }
    }

    #[test]
    fn time_scales_with_speed() {
        let c = Config { speed: 2.0, ..cfg() };
        assert!((scene_params(&c, 10.0, 1).time - 20.0).abs() < 1e-4);
    }

    #[test]
    fn time_wraps_and_stays_finite() {
        for speed in [0.1, 1.0, 3.0] {
            let c = Config { speed, ..cfg() };
            for t in [1e9, 4e9, 1e30, f32::MAX] {
                let v = scene_params(&c, t, 1).time;
                assert!(v.is_finite() && (0.0..86400.0).contains(&v), "t={t} v={v}");
            }
        }
    }

    #[test]
    fn time_never_rounds_up_to_the_wrap() {
        // -1e-30 rem_euclid 86400 is just under 86400 in f64 and rounds to
        // exactly 86400.0 in f32; the guard must fold it back to 0.
        let c = Config { speed: 1.0, ..cfg() };
        let time = scene_params(&c, -1e-30, 1).time;
        assert!((0.0..86400.0).contains(&time), "time={time}");
    }

    #[test]
    fn nonfinite_inputs_are_safe() {
        let c = Config { speed: f32::NAN, brightness: f32::NAN, ..cfg() };
        for t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -5.0] {
            let p = scene_params(&c, t, 1);
            assert!(p.time.is_finite() && (0.0..86400.0).contains(&p.time));
            assert!(p.camera.iter().all(|v| v.is_finite()));
            assert!(p.brightness.is_finite());
        }
    }

    #[test]
    fn fields_map_from_config_and_clamp() {
        let c = Config {
            brightness: 9.0,
            intensity: 0.5,
            star_density: 0.25,
            horizon: Horizon::Mountains,
            realism: Realism::Realistic,
            dance: Dance::Substorm,
            ..cfg()
        };
        let p = scene_params(&c, 0.0, 77);
        assert_eq!(p.realism, Realism::Realistic);
        assert_eq!(p.dance, Dance::Substorm);
        assert_eq!(p.brightness, 2.0); // clamped
        assert_eq!(p.intensity, 0.5);
        assert_eq!(p.star_density, 0.25);
        assert_eq!(p.horizon, Horizon::Mountains);
        assert_eq!(p.seed, 77);
    }

    #[test]
    fn every_horizon_maps_through() {
        for h in Horizon::ALL {
            let c = Config { horizon: h, ..cfg() };
            assert_eq!(scene_params(&c, 0.0, 1).horizon, h);
        }
        // No horizon is listed twice.
        for (i, a) in Horizon::ALL.iter().enumerate() {
            assert!(!Horizon::ALL[i + 1..].contains(a), "{a:?} listed twice");
        }
    }

    #[test]
    fn custom_palette_converts_u8() {
        let c = Config {
            palette: PaletteChoice::Custom([[255, 0, 128], [0, 0, 0], [255, 255, 255]]),
            ..cfg()
        };
        let p = scene_params(&c, 0.0, 1).palette;
        // sRGB swatch decoded to linear: 255 -> 1.0, 0 -> 0.0, 128 -> ~0.2195.
        assert_eq!(p[0][0], 1.0);
        assert_eq!(p[0][1], 0.0);
        assert!((p[0][2] - 0.2195).abs() < 1e-3, "{}", p[0][2]);
        assert_eq!(p[1], [0.0, 0.0, 0.0]);
        assert_eq!(p[2], [1.0, 1.0, 1.0]);
    }

    #[test]
    fn presets_are_valid_and_distinct() {
        let get = |palette| scene_params(&Config { palette, ..cfg() }, 0.0, 1).palette;
        let sets = [
            get(PaletteChoice::Classic),
            get(PaletteChoice::AllGreen),
            get(PaletteChoice::BlueTeal),
        ];
        for s in &sets {
            for c in s.iter().flatten() {
                assert!((0.0..=1.0).contains(c));
            }
        }
        assert_ne!(sets[0], sets[1]);
        assert_ne!(sets[0], sets[2]);
        assert_ne!(sets[1], sets[2]);
    }

    #[test]
    fn classic_is_green_base_purple_top() {
        let p = scene_params(&cfg(), 0.0, 1).palette;
        // Base: green dominant. Top fringe: red and blue both above green.
        assert!(p[0][1] > p[0][0] && p[0][1] > p[0][2]);
        assert!(p[1][1] > p[1][0] && p[1][1] > p[1][2]);
        assert!(p[2][0] > p[2][1] && p[2][2] > p[2][1]);
    }

    #[test]
    fn all_green_is_green_dominant() {
        let c = Config { palette: PaletteChoice::AllGreen, ..cfg() };
        for col in scene_params(&c, 0.0, 1).palette {
            assert!(col[1] > col[0] && col[1] > col[2]);
        }
    }

    #[test]
    fn blue_teal_has_no_red_dominance() {
        let c = Config { palette: PaletteChoice::BlueTeal, ..cfg() };
        for col in scene_params(&c, 0.0, 1).palette {
            assert!(col[0] < col[1].max(col[2]));
        }
    }
}
