//! The settings window's "Preview full screen" button: run the real saver
//! with the settings as they are on screen, saved or not.
//!
//! The window writes its (clamped) settings to a file in the temp folder and
//! starts this same program as `/try <file>` (see [`crate::cli::Mode::TryOut`]).
//! That process reads the file, deletes it, and runs full screen until a key
//! or the mouse ends it, as the screensaver does. Nothing is saved, and the
//! settings window stays open underneath.

use crate::config::Config;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Every file the window hands over starts with this, and nothing else
/// [`take_config`] is asked to read is ever deleted.
const FILE_PREFIX: &str = "aursavr-tryout-";

/// A new, unused path in `dir` for one hand-over. Unique per call, so two
/// quick clicks never overwrite a file the first run has yet to read.
fn handover_path(dir: &Path) -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    dir.join(format!("{FILE_PREFIX}{}-{nanos}.toml", std::process::id()))
}

/// Writes `cfg` (clamped) for a full-screen run and starts that run. Returns
/// once the new process is started, not when it ends.
pub fn launch(cfg: &Config) -> std::io::Result<()> {
    let path = handover_path(&std::env::temp_dir());
    cfg.clamped().save_to(&path)?;
    let started = std::env::current_exe()
        .and_then(|exe| std::process::Command::new(exe).arg("/try").arg(&path).spawn());
    match started {
        Ok(_child) => Ok(()),
        Err(e) => {
            let _ = std::fs::remove_file(&path);
            Err(e)
        }
    }
}

/// Reads the settings the window handed over in `path` and removes the file.
///
/// Only a file this program made (in the temp folder, with the prefix above)
/// is removed: the path comes from the command line, and `/try` must not be a
/// way to delete something else. Anything unreadable gives the defaults, as
/// [`Config::load_from`] does.
pub fn take_config(path: &Path) -> Config {
    take_config_in(path, &std::env::temp_dir())
}

fn take_config_in(path: &Path, temp_dir: &Path) -> Config {
    let cfg = Config::load_from(path);
    if is_handover_file(path, temp_dir) {
        let _ = std::fs::remove_file(path);
    }
    cfg
}

fn is_handover_file(path: &Path, temp_dir: &Path) -> bool {
    let named_right = path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with(FILE_PREFIX) && n.ends_with(".toml"));
    let in_temp = match (path.parent(), temp_dir.canonicalize()) {
        (Some(parent), Ok(temp)) => parent.canonicalize().is_ok_and(|p| p == temp),
        _ => false,
    };
    named_right && in_temp
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A unique scratch directory under the system temp dir, removed on drop.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let dir = std::env::temp_dir()
                .join(format!("aursavr-tryout-test-{}-{}", std::process::id(), name));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Scratch(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn handover_paths_are_unique_and_named_for_the_check() {
        let dir = Path::new("x");
        let (a, b) = (handover_path(dir), handover_path(dir));
        assert_ne!(a, b);
        let name = a.file_name().unwrap().to_str().unwrap();
        assert!(name.starts_with(FILE_PREFIX) && name.ends_with(".toml"), "{name}");
    }

    #[test]
    fn the_unsaved_settings_come_through_and_the_file_goes() {
        let scratch = Scratch::new("round-trip");
        let path = handover_path(&scratch.0);
        let cfg = Config { speed: 2.5, moon: false, ..Config::default() };
        cfg.save_to(&path).unwrap();
        let got = take_config_in(&path, &scratch.0);
        assert_eq!(got, cfg);
        assert!(!path.exists(), "the hand-over file is removed once read");
    }

    #[test]
    fn a_file_that_is_not_ours_is_read_but_never_deleted() {
        let scratch = Scratch::new("not-ours");
        let other = scratch.0.join("precious.toml");
        Config::default().save_to(&other).unwrap();
        take_config_in(&other, &scratch.0);
        assert!(other.exists(), "wrong name");

        let elsewhere = Scratch::new("elsewhere");
        let right_name_wrong_place = handover_path(&elsewhere.0);
        Config::default().save_to(&right_name_wrong_place).unwrap();
        take_config_in(&right_name_wrong_place, &scratch.0);
        assert!(right_name_wrong_place.exists(), "wrong folder");
    }

    #[test]
    fn a_missing_file_gives_the_defaults() {
        let scratch = Scratch::new("missing");
        assert_eq!(take_config_in(&handover_path(&scratch.0), &scratch.0), Config::default());
    }
}
