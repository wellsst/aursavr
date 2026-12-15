//! Battery-aware render profile: frame rate and render scale.

use crate::config::Config;
use crate::scene::Realism;

/// Frame rate, render scale and look the runner should use right now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Profile {
    pub fps: u32,
    pub render_scale: f32,
    /// The look to draw. On battery the Realistic look falls back to the
    /// cheap Efficient one; Efficient is never upgraded.
    pub realism: Realism,
}

/// `ACLineStatus` value for "offline", i.e. running on battery.
const AC_OFFLINE: u8 = 0;
/// `BatteryFlag` bit meaning "no system battery".
const BATTERY_FLAG_NO_BATTERY: u8 = 128;

/// True when the `GetSystemPowerStatus` fields describe a machine running on
/// battery. Only `ac_line == 0` means battery; 1 (mains), 255 (unknown) and any
/// unexpected value count as mains. A `battery_flag` with the 128 bit set
/// means there is no battery at all, which also counts as mains.
pub fn classify(ac_line: u8, battery_flag: u8) -> bool {
    ac_line == AC_OFFLINE && battery_flag != BATTERY_FLAG_NO_BATTERY
}

/// Whether the machine is on battery. Any failure to find out counts as mains.
#[cfg(windows)]
pub fn on_battery() -> bool {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: `status` is a valid, writable SYSTEM_POWER_STATUS for the call.
    match unsafe { GetSystemPowerStatus(&mut status) } {
        Ok(()) => classify(status.ACLineStatus, status.BatteryFlag),
        Err(_) => false,
    }
}

/// Non-Windows stub so the crate and its tests stay portable: always mains.
#[cfg(not(windows))]
pub fn on_battery() -> bool {
    false
}

/// Picks battery values (including the Efficient look) only when
/// `cfg.battery_aware && on_battery`, and never above the mains frame rate and
/// scale. Works
/// from a clamped copy, so the result is sane (fps >= 1, scale in (0, 1])
/// even for an unclamped `Config`.
pub fn effective_profile(cfg: &Config, on_battery: bool) -> Profile {
    let cfg = cfg.clamped();
    if cfg.battery_aware && on_battery {
        // Never above the mains values: battery is meant to cost less.
        Profile {
            fps: cfg.battery_fps.min(cfg.fps_cap),
            render_scale: cfg.battery_scale.min(cfg.resolution_scale),
            realism: Realism::Efficient,
        }
    } else {
        Profile { fps: cfg.fps_cap, render_scale: cfg.resolution_scale, realism: cfg.realism }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_never_costs_more_than_mains() {
        // A mains cap below the battery values must not be exceeded on battery.
        let cfg = Config {
            fps_cap: 10,
            battery_fps: 30,
            resolution_scale: 0.3,
            battery_scale: 0.5,
            battery_aware: true,
            ..Config::default()
        };
        let on = effective_profile(&cfg, true);
        assert_eq!(on.fps, 10);
        assert_eq!(on.render_scale, 0.3);
        // Lower battery values still win.
        let cfg = Config { battery_fps: 8, battery_scale: 0.25, ..cfg };
        let on = effective_profile(&cfg, true);
        assert_eq!(on.fps, 8);
        assert_eq!(on.render_scale, 0.25);
    }

    #[test]
    fn classify_table() {
        // (ac_line, battery_flag, on_battery)
        let cases = [
            (0, 0, true),
            (0, 1, true),
            (0, 255, true),
            (1, 0, false),
            (1, 1, false),
            (255, 0, false),
            (255, 1, false),
            (2, 0, false),
            (0, 128, false),
            (1, 128, false),
            (255, 128, false),
        ];
        for (ac, flag, want) in cases {
            assert_eq!(classify(ac, flag), want, "classify({ac}, {flag})");
        }
    }

    #[test]
    fn default_config_on_mains() {
        let p = effective_profile(&Config::default(), false);
        assert_eq!(p, Profile { fps: 30, render_scale: 0.5, realism: Realism::Realistic });
    }

    #[test]
    fn default_config_on_battery() {
        let p = effective_profile(&Config::default(), true);
        assert_eq!(p, Profile { fps: 15, render_scale: 0.35, realism: Realism::Efficient });
    }

    #[test]
    fn battery_unaware_ignores_battery() {
        let cfg = Config { battery_aware: false, ..Config::default() };
        assert_eq!(
            effective_profile(&cfg, true),
            Profile { fps: 30, render_scale: 0.5, realism: Realism::Realistic }
        );
    }

    #[test]
    fn unclamped_config_gives_sane_profile() {
        let cfg = Config { fps_cap: 0, resolution_scale: 0.0, ..Config::default() };
        let p = effective_profile(&cfg, false);
        assert!(p.fps >= 1);
        assert!(p.render_scale > 0.0 && p.render_scale <= 1.0);

        let cfg = Config {
            battery_fps: 0,
            battery_scale: f32::NAN,
            ..Config::default()
        };
        let p = effective_profile(&cfg, true);
        assert!(p.fps >= 1);
        assert!(p.render_scale > 0.0 && p.render_scale <= 1.0);
    }

    #[test]
    fn realism_is_kept_on_mains() {
        let p = effective_profile(&Config::default(), false);
        assert_eq!(p.realism, Realism::Realistic);
    }

    #[test]
    fn realistic_falls_back_to_efficient_on_battery() {
        let p = effective_profile(&Config::default(), true);
        assert_eq!(p.realism, Realism::Efficient);
    }

    #[test]
    fn battery_unaware_keeps_realism_on_battery() {
        let cfg = Config { battery_aware: false, ..Config::default() };
        assert_eq!(effective_profile(&cfg, true).realism, Realism::Realistic);
    }

    #[test]
    fn efficient_stays_efficient_everywhere() {
        let cfg = Config { realism: Realism::Efficient, ..Config::default() };
        for on_battery in [false, true] {
            assert_eq!(effective_profile(&cfg, on_battery).realism, Realism::Efficient);
        }
    }

    #[test]
    fn on_battery_does_not_panic() {
        let _ = on_battery();
    }
}
