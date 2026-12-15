//! The error log, `%APPDATA%\aursavr\aursavr.log`. Release builds have no
//! console, so failures that would otherwise only reach stderr (start-up
//! errors, panics, the saver falling back to black screens) are also
//! appended here, best effort.
//!
//! The log is only written when `APPDATA` gives an absolute path: a relative
//! one would land in the working directory, which for a screensaver is often
//! System32.

use crate::config::Config;
use std::io::Write;
use std::path::{Path, PathBuf};

/// The log is started afresh once it grows past this.
pub const LOG_LIMIT: u64 = 64 * 1024;

/// The log file next to the config at `config_path`, or `None` when that
/// path is relative (no usable `APPDATA`).
pub fn log_path_for(config_path: &Path) -> Option<PathBuf> {
    config_path
        .parent()
        .filter(|_| config_path.is_absolute())
        .map(|dir| dir.join("aursavr.log"))
}

/// Appends one line to the log at `path`, prefixed with a Unix timestamp.
/// Best effort: any failure is ignored. A log already past [`LOG_LIMIT`] is
/// truncated first.
pub fn append(path: &Path, line: &str) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let too_big = std::fs::metadata(path).is_ok_and(|m| m.len() > LOG_LIMIT);
    let file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .append(!too_big)
        .truncate(too_big)
        .open(path);
    if let Ok(mut file) = file {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let _ = writeln!(file, "[unix {secs}] {line}");
    }
}

/// The log line for a panic: its location (file:line:column) and message.
pub fn panic_line(message: Option<&str>, location: Option<(&str, u32, u32)>) -> String {
    let at = match location {
        Some((file, line, column)) => format!("{file}:{line}:{column}"),
        None => "an unknown location".to_owned(),
    };
    format!("aursavr: panic at {at}: {}", message.unwrap_or("(no message)"))
}

/// Appends `line` to the log, if there is a usable log location.
pub fn append_to_log(line: &str) {
    if let Some(path) = log_path_for(&Config::default_path()) {
        append(&path, line);
    }
}

/// Reports a diagnostic: to stderr, and to the log file.
pub fn log_line(msg: &str) {
    eprintln!("{msg}");
    append_to_log(msg);
}

/// Installs a panic hook that also appends the panic to the log, then runs
/// the previous (default) hook, which prints it to stderr as usual.
pub fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let location = info.location().map(|l| (l.file(), l.line(), l.column()));
        append_to_log(&panic_line(info.payload_as_str(), location));
        previous(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A unique scratch directory under the system temp dir, removed on drop.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let dir = std::env::temp_dir()
                .join(format!("aursavr-log-test-{}-{}", std::process::id(), name));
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
    fn log_path_sits_next_to_an_absolute_config() {
        let config = std::env::temp_dir().join("aursavr").join("config.toml");
        assert_eq!(
            log_path_for(&config),
            Some(std::env::temp_dir().join("aursavr").join("aursavr.log"))
        );
    }

    #[test]
    fn no_log_path_for_a_relative_config() {
        assert_eq!(log_path_for(Path::new("aursavr/config.toml")), None);
    }

    #[test]
    fn append_adds_timestamped_lines_and_creates_the_dir() {
        let scratch = Scratch::new("append");
        let path = scratch.0.join("sub").join("aursavr.log");
        append(&path, "first");
        append(&path, "second");
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].starts_with("[unix ") && lines[0].ends_with("] first"), "{text}");
        assert!(lines[1].ends_with("] second"), "{text}");
    }

    #[test]
    fn append_starts_afresh_past_the_limit() {
        let scratch = Scratch::new("limit");
        let path = scratch.0.join("aursavr.log");
        std::fs::write(&path, vec![b'#'; LOG_LIMIT as usize + 1]).unwrap();
        append(&path, "fresh");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains('#'), "old content kept");
        assert!(text.ends_with("] fresh\n"), "{text}");
    }

    #[test]
    fn panic_line_has_location_and_message() {
        assert_eq!(
            panic_line(Some("boom"), Some(("src/saver.rs", 12, 5))),
            "aursavr: panic at src/saver.rs:12:5: boom"
        );
    }

    #[test]
    fn panic_line_without_message_or_location() {
        assert_eq!(panic_line(None, None), "aursavr: panic at an unknown location: (no message)");
    }
}
