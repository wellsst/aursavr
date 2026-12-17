//! User configuration: defaults, clamping and never-failing load/save.

use crate::scene::{Dance, Detail, Horizon, Occasions, Realism, TreeLight, TreeShape};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Which colour set the aurora uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaletteChoice {
    Classic,
    AllGreen,
    BlueTeal,
    Custom([[u8; 3]; 3]),
}

/// Saver settings. Every field has a default, so partial files are fine.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub palette: PaletteChoice,
    pub brightness: f32,
    pub star_density: f32,
    pub horizon: Horizon,
    pub realism: Realism,
    /// How the Realistic aurora moves; Efficient ignores it.
    pub dance: Dance,
    /// How rich (and costly) the Realistic aurora is; Efficient ignores it.
    pub detail: Detail,
    /// How the foreground trees are drawn; Efficient ignores it.
    pub tree_shape: TreeShape,
    /// How the aurora lights the land; Efficient ignores it.
    pub tree_light: TreeLight,
    /// Whether the scene follows the calendar; Efficient ignores it.
    pub occasions: Occasions,
    /// Whether the moon shows, at the phase it really has; Efficient ignores it.
    pub moon: bool,
    /// Whether two planets shine among the stars; Efficient ignores it.
    pub planets: bool,
    /// Whether a satellite crosses the sky now and then; Efficient ignores it.
    pub satellites: bool,
    /// Whether a faint Milky Way crosses the sky; Efficient ignores it.
    pub milky_way: bool,
    /// Whether animals pass now and then (geese in season, an owl, a fox or a
    /// deer, a loon on a lake in summer); Efficient ignores it.
    pub wildlife: bool,
    pub speed: f32,
    pub intensity: f32,
    pub camera_enabled: bool,
    pub camera_speed: f32,
    pub fps_cap: u32,
    pub resolution_scale: f32,
    pub battery_aware: bool,
    pub battery_fps: u32,
    pub battery_scale: f32,
    pub blank_secondary: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            palette: PaletteChoice::Classic,
            brightness: 1.0,
            star_density: 0.3,
            horizon: Horizon::Pines,
            realism: Realism::Realistic,
            dance: Dance::Calm,
            detail: Detail::Standard,
            tree_shape: TreeShape::Natural,
            tree_light: TreeLight::Soft,
            occasions: Occasions::Auto,
            moon: true,
            planets: true,
            satellites: true,
            milky_way: true,
            wildlife: true,
            speed: 1.0,
            intensity: 1.0,
            camera_enabled: true,
            camera_speed: 1.0,
            fps_cap: 30,
            resolution_scale: 0.5,
            battery_aware: true,
            battery_fps: 15,
            battery_scale: 0.35,
            blank_secondary: false,
        }
    }
}

/// Non-finite values (NaN, +/-inf) become `default`; the rest clamp to `lo..=hi`.
fn clamp_f32(v: f32, default: f32, lo: f32, hi: f32) -> f32 {
    if v.is_finite() {
        v.clamp(lo, hi)
    } else {
        default
    }
}

impl Config {
    /// Returns a copy with every numeric field forced into its valid range.
    pub fn clamped(self) -> Config {
        let d = Config::default();
        Config {
            brightness: clamp_f32(self.brightness, d.brightness, 0.2, 2.0),
            star_density: clamp_f32(self.star_density, d.star_density, 0.0, 1.0),
            speed: clamp_f32(self.speed, d.speed, 0.1, 3.0),
            intensity: clamp_f32(self.intensity, d.intensity, 0.2, 2.0),
            camera_speed: clamp_f32(self.camera_speed, d.camera_speed, 0.0, 3.0),
            fps_cap: self.fps_cap.clamp(5, 60),
            resolution_scale: clamp_f32(self.resolution_scale, d.resolution_scale, 0.25, 1.0),
            battery_fps: self.battery_fps.clamp(5, 30),
            battery_scale: clamp_f32(self.battery_scale, d.battery_scale, 0.25, 1.0),
            ..self
        }
    }

    /// Restores every setting to its default.
    pub fn reset(&mut self) {
        *self = Config::default();
    }

    /// Reads the config at `path`. Never fails: a missing, unreadable or
    /// corrupt file yields defaults, and a file with some invalid fields keeps
    /// the valid ones. Unknown keys are ignored. The result is clamped.
    pub fn load_from(path: &Path) -> Config {
        Config::load_checked(path).0
    }

    /// Loads the config at [`Config::default_path`], noting in the log file
    /// anything that made it fall back to defaults.
    pub fn load() -> Config {
        let (config, warning) = Config::load_checked(&Config::default_path());
        if let Some(warning) = warning {
            crate::log::log_line(&format!("aursavr: {warning}"));
        }
        config
    }

    /// As [`Config::load_from`], plus a warning when the file exists but could
    /// not be used in full: unreadable, not TOML (all defaults), or with fields
    /// whose values were invalid (those fields default, the rest are kept).
    /// A missing file is normal and gives no warning.
    pub fn load_checked(path: &Path) -> (Config, Option<String>) {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Config::default(), None),
            Err(e) => {
                let warning = format!("cannot read {}: {e}; using defaults", path.display());
                return (Config::default(), Some(warning));
            }
        };
        let table = match text.parse::<toml::Table>() {
            Ok(table) => table,
            Err(e) => {
                let warning =
                    format!("{} is not valid TOML ({}); using defaults", path.display(), e.message());
                return (Config::default(), Some(warning));
            }
        };

        let mut c = Config::default();
        let mut invalid: Vec<&str> = Vec::new();
        // Each present key is deserialized on its own, so one bad value only
        // costs that field its default.
        macro_rules! take {
            ($($field:ident),* $(,)?) => {$(
                if let Some(v) = table.get(stringify!($field)) {
                    match v.clone().try_into() {
                        Ok(v) => c.$field = v,
                        Err(_) => invalid.push(stringify!($field)),
                    }
                }
            )*};
        }
        take!(
            palette,
            brightness,
            star_density,
            horizon,
            realism,
            dance,
            detail,
            tree_shape,
            tree_light,
            occasions,
            moon,
            planets,
            satellites,
            milky_way,
            wildlife,
            speed,
            intensity,
            camera_enabled,
            camera_speed,
            fps_cap,
            resolution_scale,
            battery_aware,
            battery_fps,
            battery_scale,
            blank_secondary,
        );
        let warning = (!invalid.is_empty()).then(|| {
            format!("{}: ignored invalid value for {}", path.display(), invalid.join(", "))
        });
        (c.clamped(), warning)
    }

    /// Writes the config to `path`, creating parent directories. The write
    /// goes to a temporary sibling file first and is then renamed into place.
    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)?;
        }
        let mut tmp_name = path.file_name().unwrap_or_default().to_os_string();
        tmp_name.push(".tmp");
        let tmp = path.with_file_name(tmp_name);
        let result = std::fs::write(&tmp, text).and_then(|()| std::fs::rename(&tmp, path));
        if result.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        result
    }

    /// `%APPDATA%\aursavr\config.toml`, or a relative `aursavr\config.toml`
    /// when `APPDATA` is unset or empty.
    pub fn default_path() -> PathBuf {
        let base = std::env::var_os("APPDATA")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_default();
        base.join("aursavr").join("config.toml")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// A unique scratch directory under the system temp dir, removed on drop.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let dir = std::env::temp_dir()
                .join(format!("aursavr-config-test-{}-{}", std::process::id(), name));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Scratch(dir)
        }

        fn file(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn defaults_match_brief() {
        let c = Config::default();
        assert_eq!(c.palette, PaletteChoice::Classic);
        assert_eq!(c.brightness, 1.0);
        assert_eq!(c.star_density, 0.3);
        assert_eq!(c.horizon, Horizon::Pines);
        assert_eq!(c.speed, 1.0);
        assert_eq!(c.intensity, 1.0);
        assert!(c.camera_enabled);
        assert_eq!(c.camera_speed, 1.0);
        assert_eq!(c.fps_cap, 30);
        assert_eq!(c.resolution_scale, 0.5);
        assert!(c.battery_aware);
        assert_eq!(c.battery_fps, 15);
        assert_eq!(c.battery_scale, 0.35);
        assert!(!c.blank_secondary);
    }

    #[test]
    fn defaults_are_already_clamped() {
        assert_eq!(Config::default().clamped(), Config::default());
    }

    #[test]
    fn save_then_load_round_trips() {
        let s = Scratch::new("roundtrip");
        let path = s.file("config.toml");
        let c = Config {
            palette: PaletteChoice::BlueTeal,
            brightness: 1.5,
            star_density: 0.25,
            horizon: Horizon::Mountains,
            realism: Realism::Efficient,
            dance: Dance::Substorm,
            detail: Detail::Rich,
            tree_shape: TreeShape::Simple,
            tree_light: TreeLight::Rich,
            occasions: Occasions::Off,
            moon: false,
            planets: false,
            satellites: false,
            milky_way: false,
            wildlife: false,
            speed: 2.0,
            intensity: 0.75,
            camera_enabled: false,
            camera_speed: 0.5,
            fps_cap: 45,
            resolution_scale: 0.75,
            battery_aware: false,
            battery_fps: 10,
            battery_scale: 0.5,
            blank_secondary: true,
        };
        c.save_to(&path).unwrap();
        assert_eq!(Config::load_from(&path), c);
    }

    #[test]
    fn a_missing_file_gives_defaults_without_a_warning() {
        let s = Scratch::new("warn-missing");
        let (c, warning) = Config::load_checked(&s.file("nope.toml"));
        assert_eq!(c, Config::default());
        assert_eq!(warning, None);
    }

    #[test]
    fn a_corrupt_file_warns_and_gives_defaults() {
        let s = Scratch::new("warn-corrupt");
        let path = s.file("config.toml");
        fs::write(&path, "this is [not toml").unwrap();
        let (c, warning) = Config::load_checked(&path);
        assert_eq!(c, Config::default());
        assert!(warning.unwrap().contains("not valid TOML"));
    }

    #[test]
    fn an_invalid_field_is_named_in_the_warning_and_keeps_the_rest() {
        let s = Scratch::new("warn-field");
        let path = s.file("config.toml");
        fs::write(&path, "fps_cap = \"fast\"\nbrightness = 1.5\n").unwrap();
        let (c, warning) = Config::load_checked(&path);
        assert_eq!(c.fps_cap, Config::default().fps_cap);
        assert_eq!(c.brightness, 1.5);
        let w = warning.unwrap();
        assert!(w.contains("fps_cap") && !w.contains("brightness"), "{w}");
    }

    #[test]
    fn a_clean_file_loads_without_a_warning() {
        let s = Scratch::new("warn-clean");
        let path = s.file("config.toml");
        Config::default().save_to(&path).unwrap();
        assert_eq!(Config::load_checked(&path).1, None);
    }

    #[test]
    fn custom_palette_round_trips() {
        let s = Scratch::new("custom");
        let path = s.file("config.toml");
        let c = Config {
            palette: PaletteChoice::Custom([[1, 2, 3], [40, 50, 60], [255, 0, 128]]),
            horizon: Horizon::Flat,
            ..Config::default()
        };
        c.save_to(&path).unwrap();
        assert_eq!(Config::load_from(&path), c);
    }

    #[test]
    fn every_palette_choice_round_trips() {
        let s = Scratch::new("palettes");
        let path = s.file("config.toml");
        for p in [PaletteChoice::Classic, PaletteChoice::AllGreen, PaletteChoice::BlueTeal] {
            let c = Config { palette: p, ..Config::default() };
            c.save_to(&path).unwrap();
            assert_eq!(Config::load_from(&path), c);
        }
    }

    #[test]
    fn every_dance_round_trips_as_a_lowercase_name() {
        let s = Scratch::new("dances");
        let path = s.file("config.toml");
        for (d, name) in
            [(Dance::Calm, "calm"), (Dance::Rolling, "rolling"), (Dance::Substorm, "substorm")]
        {
            let c = Config { dance: d, ..Config::default() };
            c.save_to(&path).unwrap();
            let text = fs::read_to_string(&path).unwrap();
            assert!(text.contains(&format!("dance = \"{name}\"")), "{text}");
            assert_eq!(Config::load_from(&path), c);
        }
    }

    #[test]
    fn every_horizon_round_trips_as_a_lowercase_name() {
        let s = Scratch::new("horizons");
        let path = s.file("config.toml");
        // The first three names predate the others: saved configs use them.
        let names = [
            (Horizon::Pines, "pines"),
            (Horizon::Mountains, "mountains"),
            (Horizon::Flat, "flat"),
            (Horizon::Forest, "forest"),
            (Horizon::Lake, "lake"),
        ];
        assert_eq!(names.len(), Horizon::ALL.len());
        for (h, name) in names {
            assert!(Horizon::ALL.contains(&h));
            let c = Config { horizon: h, ..Config::default() };
            c.save_to(&path).unwrap();
            let text = fs::read_to_string(&path).unwrap();
            assert!(text.contains(&format!("horizon = \"{name}\"")), "{text}");
            assert_eq!(Config::load_from(&path), c);
            fs::write(&path, format!("horizon = \"{name}\"\n")).unwrap();
            assert_eq!(Config::load_from(&path).horizon, h);
        }
        // An unknown name falls back to the default and spares the rest.
        fs::write(&path, "horizon = \"desert\"\nfps_cap = 20\n").unwrap();
        let c = Config::load_from(&path);
        assert_eq!(c.horizon, Horizon::Pines);
        assert_eq!(c.fps_cap, 20);
    }

    #[test]
    fn every_detail_round_trips_as_a_lowercase_name() {
        let s = Scratch::new("details");
        let path = s.file("config.toml");
        let names =
            [(Detail::Light, "light"), (Detail::Standard, "standard"), (Detail::Rich, "rich")];
        assert_eq!(names.len(), Detail::ALL.len());
        for (d, name) in names {
            let c = Config { detail: d, ..Config::default() };
            c.save_to(&path).unwrap();
            let text = fs::read_to_string(&path).unwrap();
            assert!(text.contains(&format!("detail = \"{name}\"")), "{text}");
            assert_eq!(Config::load_from(&path), c);
            fs::write(&path, format!("detail = \"{name}\"\n")).unwrap();
            assert_eq!(Config::load_from(&path).detail, d);
        }
    }

    #[test]
    fn detail_defaults_to_standard_and_survives_a_bad_or_missing_value() {
        assert_eq!(Config::default().detail, Detail::Standard);
        let s = Scratch::new("baddetail");
        let path = s.file("config.toml");
        fs::write(&path, "detail = \"ultra\"\nfps_cap = 20\n").unwrap();
        let c = Config::load_from(&path);
        assert_eq!(c.detail, Detail::Standard);
        assert_eq!(c.fps_cap, 20);
        // A config saved before the setting existed keeps everything else.
        fs::write(&path, "realism = \"realistic\"\ndance = \"calm\"\nhorizon = \"lake\"\n").unwrap();
        let c = Config::load_from(&path);
        assert_eq!(c.detail, Detail::Standard);
        assert_eq!(c.realism, Realism::Realistic);
        assert_eq!(c.dance, Dance::Calm);
        assert_eq!(c.horizon, Horizon::Lake);
    }

    #[test]
    fn every_tree_setting_round_trips_as_a_lowercase_name() {
        let s = Scratch::new("trees");
        let path = s.file("config.toml");
        let shapes = [(TreeShape::Simple, "simple"), (TreeShape::Natural, "natural")];
        assert_eq!(shapes.len(), TreeShape::ALL.len());
        for (v, name) in shapes {
            let c = Config { tree_shape: v, ..Config::default() };
            c.save_to(&path).unwrap();
            let text = fs::read_to_string(&path).unwrap();
            assert!(text.contains(&format!("tree_shape = \"{name}\"")), "{text}");
            assert_eq!(Config::load_from(&path), c);
            fs::write(&path, format!("tree_shape = \"{name}\"\n")).unwrap();
            assert_eq!(Config::load_from(&path).tree_shape, v);
        }
        let lights =
            [(TreeLight::Off, "off"), (TreeLight::Soft, "soft"), (TreeLight::Rich, "rich")];
        assert_eq!(lights.len(), TreeLight::ALL.len());
        for (v, name) in lights {
            let c = Config { tree_light: v, ..Config::default() };
            c.save_to(&path).unwrap();
            let text = fs::read_to_string(&path).unwrap();
            assert!(text.contains(&format!("tree_light = \"{name}\"")), "{text}");
            assert_eq!(Config::load_from(&path), c);
            fs::write(&path, format!("tree_light = \"{name}\"\n")).unwrap();
            assert_eq!(Config::load_from(&path).tree_light, v);
        }
    }

    #[test]
    fn tree_settings_default_to_natural_and_soft_and_survive_bad_values() {
        assert_eq!(Config::default().tree_shape, TreeShape::Natural);
        assert_eq!(Config::default().tree_light, TreeLight::Soft);
        let s = Scratch::new("badtrees");
        let path = s.file("config.toml");
        // One bad value costs only that field; the other new key and the rest stay.
        fs::write(&path, "tree_shape = \"bushy\"\ntree_light = \"rich\"\nfps_cap = 20\n").unwrap();
        let c = Config::load_from(&path);
        assert_eq!(c.tree_shape, TreeShape::Natural);
        assert_eq!(c.tree_light, TreeLight::Rich);
        assert_eq!(c.fps_cap, 20);
        // A config saved before the settings existed gets the defaults.
        fs::write(&path, "realism = \"realistic\"\nhorizon = \"lake\"\n").unwrap();
        let c = Config::load_from(&path);
        assert_eq!((c.tree_shape, c.tree_light), (TreeShape::Natural, TreeLight::Soft));
        assert_eq!(c.horizon, Horizon::Lake);
    }

    #[test]
    fn new_installs_start_realistic_with_a_calm_standard_aurora() {
        let c = Config::default();
        assert_eq!(c.realism, Realism::Realistic);
        assert_eq!(c.dance, Dance::Calm);
        assert_eq!(c.detail, Detail::Standard);
    }

    #[test]
    fn dance_defaults_to_calm_and_survives_a_bad_value() {
        let s = Scratch::new("baddance");
        let path = s.file("config.toml");
        fs::write(&path, "dance = \"tango\"\nfps_cap = 20\n").unwrap();
        let c = Config::load_from(&path);
        assert_eq!(c.dance, Dance::Calm);
        assert_eq!(c.fps_cap, 20);
        fs::write(&path, "dance = \"rolling\"\n").unwrap();
        assert_eq!(Config::load_from(&path).dance, Dance::Rolling);
    }

    #[test]
    fn missing_file_gives_defaults() {
        let s = Scratch::new("missing");
        assert_eq!(Config::load_from(&s.file("nope.toml")), Config::default());
    }

    #[test]
    fn empty_file_gives_defaults() {
        let s = Scratch::new("empty");
        let path = s.file("config.toml");
        fs::write(&path, "").unwrap();
        assert_eq!(Config::load_from(&path), Config::default());
    }

    #[test]
    fn garbage_gives_defaults() {
        let s = Scratch::new("garbage");
        let path = s.file("config.toml");
        fs::write(&path, "this is [[ not = toml {{{ \u{1}\u{2}").unwrap();
        assert_eq!(Config::load_from(&path), Config::default());
        fs::write(&path, [0xffu8, 0xfe, 0x00, 0x80, 0x81]).unwrap();
        assert_eq!(Config::load_from(&path), Config::default());
    }

    #[test]
    fn directory_in_place_of_file_gives_defaults() {
        let s = Scratch::new("isdir");
        assert_eq!(Config::load_from(&s.0), Config::default());
    }

    #[test]
    fn unknown_key_ignored_and_valid_key_honoured() {
        let s = Scratch::new("unknown");
        let path = s.file("config.toml");
        fs::write(&path, "bogus_key = 7\nfps_cap = 20\n").unwrap();
        let c = Config::load_from(&path);
        assert_eq!(c.fps_cap, 20);
        assert_eq!(c, Config { fps_cap: 20, ..Config::default() });
    }

    #[test]
    fn one_invalid_field_keeps_the_valid_ones() {
        let s = Scratch::new("partial");
        let path = s.file("config.toml");
        fs::write(
            &path,
            "fps_cap = \"abc\"\nbrightness = 1.5\nhorizon = \"mountains\"\npalette = \"nonsense\"\nbattery_aware = false\n",
        )
        .unwrap();
        let c = Config::load_from(&path);
        assert_eq!(c.fps_cap, 30);
        assert_eq!(c.palette, PaletteChoice::Classic);
        assert_eq!(c.brightness, 1.5);
        assert_eq!(c.horizon, Horizon::Mountains);
        assert!(!c.battery_aware);
    }

    #[test]
    fn load_returns_clamped_values() {
        let s = Scratch::new("loadclamp");
        let path = s.file("config.toml");
        fs::write(&path, "fps_cap = 100000\nresolution_scale = -3.0\nbrightness = nan\n").unwrap();
        let c = Config::load_from(&path);
        assert_eq!(c.fps_cap, 60);
        assert_eq!(c.resolution_scale, 0.25);
        assert_eq!(c.brightness, 1.0);
    }

    #[test]
    fn clamped_fixes_out_of_range_values() {
        let c = Config {
            fps_cap: 0,
            resolution_scale: -1.0,
            brightness: f32::NAN,
            battery_fps: 10_000,
            ..Config::default()
        }
        .clamped();
        assert_eq!(c.fps_cap, 5);
        assert_eq!(c.resolution_scale, 0.25);
        assert_eq!(c.brightness, 1.0);
        assert_eq!(c.battery_fps, 30);

        assert_eq!(Config { fps_cap: 10_000, ..Config::default() }.clamped().fps_cap, 60);
    }

    #[test]
    fn clamped_covers_every_range() {
        let lo = Config {
            brightness: -9.0,
            star_density: -9.0,
            speed: -9.0,
            intensity: -9.0,
            camera_speed: -9.0,
            fps_cap: 0,
            resolution_scale: -9.0,
            battery_fps: 0,
            battery_scale: -9.0,
            ..Config::default()
        }
        .clamped();
        assert_eq!(
            (lo.brightness, lo.star_density, lo.speed, lo.intensity, lo.camera_speed),
            (0.2, 0.0, 0.1, 0.2, 0.0)
        );
        assert_eq!((lo.fps_cap, lo.resolution_scale), (5, 0.25));
        assert_eq!((lo.battery_fps, lo.battery_scale), (5, 0.25));

        let hi = Config {
            brightness: 99.0,
            star_density: 99.0,
            speed: 99.0,
            intensity: 99.0,
            camera_speed: 99.0,
            fps_cap: u32::MAX,
            resolution_scale: 99.0,
            battery_fps: u32::MAX,
            battery_scale: 99.0,
            ..Config::default()
        }
        .clamped();
        assert_eq!(
            (hi.brightness, hi.star_density, hi.speed, hi.intensity, hi.camera_speed),
            (2.0, 1.0, 3.0, 2.0, 3.0)
        );
        assert_eq!((hi.fps_cap, hi.resolution_scale), (60, 1.0));
        assert_eq!((hi.battery_fps, hi.battery_scale), (30, 1.0));
    }

    #[test]
    fn clamped_maps_non_finite_to_each_default() {
        let d = Config::default();
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let c = Config {
                brightness: bad,
                star_density: bad,
                speed: bad,
                intensity: bad,
                camera_speed: bad,
                resolution_scale: bad,
                battery_scale: bad,
                ..d
            }
            .clamped();
            assert_eq!(c, d);
        }
    }

    #[test]
    fn reset_restores_defaults() {
        let mut c = Config { fps_cap: 5, camera_enabled: false, ..Config::default() };
        c.reset();
        assert_eq!(c, Config::default());
    }

    #[test]
    fn save_creates_parent_directories_and_leaves_no_temp_file() {
        let s = Scratch::new("mkdirs");
        let path = s.0.join("a").join("b").join("config.toml");
        Config::default().save_to(&path).unwrap();
        assert!(path.is_file());
        let names: Vec<_> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names.len(), 1, "unexpected leftovers: {names:?}");
    }

    #[test]
    fn save_overwrites_existing_file() {
        let s = Scratch::new("overwrite");
        let path = s.file("config.toml");
        Config::default().save_to(&path).unwrap();
        let c = Config { fps_cap: 12, ..Config::default() };
        c.save_to(&path).unwrap();
        assert_eq!(Config::load_from(&path), c);
    }

    #[test]
    fn default_path_ends_with_aursavr_config() {
        let p = Config::default_path();
        assert!(p.ends_with(Path::new("aursavr").join("config.toml")));
    }

    #[test]
    fn moon_is_on_by_default_and_round_trips_off() {
        assert!(Config::default().moon);
        let s = Scratch::new("moon");
        let path = s.file("config.toml");
        Config { moon: false, ..Config::default() }.save_to(&path).unwrap();
        assert!(!Config::load_from(&path).moon);
        // An older file without the key still gets the moon.
        std::fs::write(&path, "brightness = 1.0\n").unwrap();
        assert!(Config::load_from(&path).moon);
    }

    #[test]
    fn satellites_and_the_milky_way_are_on_by_default_and_round_trip_off() {
        assert!(Config::default().satellites && Config::default().milky_way);
        let s = Scratch::new("sky-extras");
        let path = s.file("config.toml");
        Config { satellites: false, ..Config::default() }.save_to(&path).unwrap();
        let loaded = Config::load_from(&path);
        assert!(!loaded.satellites && loaded.milky_way);
        Config { milky_way: false, ..Config::default() }.save_to(&path).unwrap();
        let loaded = Config::load_from(&path);
        assert!(loaded.satellites && !loaded.milky_way);
        // An older file without the keys still gets both.
        std::fs::write(&path, "brightness = 1.0\n").unwrap();
        let loaded = Config::load_from(&path);
        assert!(loaded.satellites && loaded.milky_way);
    }

    #[test]
    fn planets_are_on_by_default_and_round_trip_off() {
        assert!(Config::default().planets);
        let s = Scratch::new("planets");
        let path = s.file("config.toml");
        Config { planets: false, ..Config::default() }.save_to(&path).unwrap();
        assert!(!Config::load_from(&path).planets);
        // An older file without the key still gets the planets.
        std::fs::write(&path, "brightness = 1.0\n").unwrap();
        assert!(Config::load_from(&path).planets);
    }

    #[test]
    fn wildlife_is_on_by_default_and_round_trips_off() {
        assert!(Config::default().wildlife);
        let s = Scratch::new("wildlife");
        let path = s.file("config.toml");
        Config { wildlife: false, ..Config::default() }.save_to(&path).unwrap();
        assert!(!Config::load_from(&path).wildlife);
        // An older file without the key still gets the wildlife.
        std::fs::write(&path, "brightness = 1.0\n").unwrap();
        assert!(Config::load_from(&path).wildlife);
    }

    #[test]
    fn occasions_round_trips() {
        assert_eq!(Config::default().occasions, Occasions::Auto);
        let off = Config { occasions: Occasions::Off, ..Config::default() };
        let text = toml::to_string(&off).unwrap();
        assert!(text.contains("occasions = \"off\""), "{text}");
        let dir = std::env::temp_dir().join(format!("aursavr-occasions-{}", std::process::id()));
        let path = dir.join("config.toml");
        off.save_to(&path).unwrap();
        let loaded = Config::load_from(&path);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(loaded.occasions, Occasions::Off);
    }
}
