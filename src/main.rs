// Release builds (the .scr) are GUI programs: no console window flashes up.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use aursavr::cli::{parse_args, Mode};
use aursavr::config::Config;

fn main() {
    // A release build has no console, so panics would vanish: also log them.
    aursavr::log::install_panic_hook();
    // Lossy, so a non-UTF-8 argument cannot panic; it just won't match a flag.
    let args: Vec<String> =
        std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    let result = match parse_args(&args) {
        Mode::Configure => {
            aursavr::settings::run_settings(Config::load())
        }
        #[cfg(windows)]
        Mode::Preview(hwnd) => aursavr::preview::run_preview(hwnd),
        #[cfg(not(windows))]
        Mode::Preview(_) => Err("the /p preview is Windows-only".into()),
        #[cfg(windows)]
        Mode::Run => aursavr::saver::run(Config::load()),
        #[cfg(not(windows))]
        Mode::Run => Err("the full-screen saver is Windows-only".into()),
        #[cfg(windows)]
        Mode::TryOut(path) => aursavr::saver::try_out(aursavr::tryout::take_config(&path)),
        #[cfg(not(windows))]
        Mode::TryOut(_) => Err("the full-screen preview is Windows-only".into()),
        Mode::Warm => aursavr::warm::run(),
    };
    if let Err(e) = result {
        // To stderr and, with a real %APPDATA%, to aursavr.log.
        aursavr::log::log_line(&format!("aursavr: {e}"));
        std::process::exit(1);
    }
}
