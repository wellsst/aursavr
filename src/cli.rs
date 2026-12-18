use std::path::PathBuf;

/// How Windows launched the screensaver.
#[derive(Debug, PartialEq, Eq, Clone)]
pub enum Mode {
    /// `/s`: run full screen.
    Run,
    /// `/c`, no arguments, or anything unrecognised: show settings.
    Configure,
    /// `/p <hwnd>`: render into the preview window with this handle (> 0).
    Preview(isize),
    /// `/warm`: build the renderer once and exit, so the graphics driver has
    /// it cached before the saver is first needed. The install script runs it.
    Warm,
    /// `/try <config>`: run full screen like `/s`, but with the settings in
    /// this file (the settings window writes its unsaved ones there) and
    /// ignoring the battery. Not something Windows ever passes.
    TryOut(PathBuf),
}

/// Parse the screensaver arguments (program name excluded).
///
/// Flags are case-insensitive and may start with `/` or `-`. A value may
/// follow a colon (`/p:1234`) or be the next argument (`/p 1234`).
pub fn parse_args(args: &[String]) -> Mode {
    let Some(first) = args.first() else {
        return Mode::Configure;
    };
    let lowered = first.to_lowercase();
    let flag = lowered.trim_start_matches(['/', '-']);
    let (name, inline_value) = match flag.split_once(':') {
        Some((name, value)) => (name, Some(value)),
        None => (flag, None),
    };
    match name {
        "s" => Mode::Run,
        "warm" => Mode::Warm,
        // The path keeps its case (and any colons), so it comes from the
        // argument as typed, not from the lowercased copy.
        "try" => first
            .split_once(':')
            .map(|(_, path)| path)
            .or(args.get(1).map(String::as_str))
            .filter(|path| !path.is_empty())
            .map_or(Mode::Configure, |path| Mode::TryOut(path.into())),
        "p" => inline_value
            .or(args.get(1).map(String::as_str))
            .and_then(|v| v.trim().parse::<isize>().ok())
            // A window handle is never zero or negative.
            .filter(|&h| h > 0)
            .map_or(Mode::Configure, Mode::Preview),
        _ => Mode::Configure,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Mode {
        let owned: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        parse_args(&owned)
    }

    #[test]
    fn s_flag_runs() {
        assert_eq!(parse(&["/s"]), Mode::Run);
    }

    #[test]
    fn uppercase_s_flag_runs() {
        assert_eq!(parse(&["/S"]), Mode::Run);
    }

    #[test]
    fn c_flag_configures() {
        assert_eq!(parse(&["/c"]), Mode::Configure);
    }

    #[test]
    fn c_flag_with_window_handle_configures() {
        assert_eq!(parse(&["/c:1234"]), Mode::Configure);
    }

    #[test]
    fn no_args_configures() {
        assert_eq!(parse(&[]), Mode::Configure);
    }

    #[test]
    fn p_flag_with_separate_handle_previews() {
        assert_eq!(parse(&["/p", "1234"]), Mode::Preview(1234));
    }

    #[test]
    fn p_flag_with_colon_handle_previews() {
        assert_eq!(parse(&["/p:1234"]), Mode::Preview(1234));
    }

    #[test]
    fn p_flag_without_handle_configures() {
        assert_eq!(parse(&["/p"]), Mode::Configure);
    }

    #[test]
    fn p_flag_with_non_numeric_handle_configures() {
        assert_eq!(parse(&["/p", "abc"]), Mode::Configure);
    }

    #[test]
    fn p_flag_with_zero_handle_configures() {
        assert_eq!(parse(&["/p", "0"]), Mode::Configure);
        assert_eq!(parse(&["/p:0"]), Mode::Configure);
    }

    #[test]
    fn p_flag_with_negative_handle_configures() {
        assert_eq!(parse(&["/p", "-5"]), Mode::Configure);
        assert_eq!(parse(&["/p:-1"]), Mode::Configure);
    }

    #[test]
    fn p_flag_with_overflowing_handle_configures() {
        assert_eq!(parse(&["/p", "99999999999999999999"]), Mode::Configure);
    }

    #[test]
    fn uppercase_p_with_colon_previews() {
        assert_eq!(parse(&["/P:1234"]), Mode::Preview(1234));
    }

    #[test]
    fn odd_input_configures_without_panicking() {
        assert_eq!(parse(&[""]), Mode::Configure);
        assert_eq!(parse(&["/"]), Mode::Configure);
        assert_eq!(parse(&["/ä"]), Mode::Configure);
        assert_eq!(parse(&["/\u{FFFD}"]), Mode::Configure);
    }

    #[test]
    fn warm_flag_warms_up() {
        assert_eq!(parse(&["/warm"]), Mode::Warm);
        assert_eq!(parse(&["--WARM"]), Mode::Warm);
    }

    #[test]
    fn try_flag_takes_a_config_path_as_the_next_argument() {
        assert_eq!(
            parse(&["/try", r"C:\Temp\Aur Savr\a.toml"]),
            Mode::TryOut(r"C:\Temp\Aur Savr\a.toml".into())
        );
    }

    #[test]
    fn try_flag_keeps_the_case_and_colons_of_an_inline_path() {
        assert_eq!(
            parse(&[r"/TRY:C:\Temp\Mixed.toml"]),
            Mode::TryOut(r"C:\Temp\Mixed.toml".into())
        );
    }

    #[test]
    fn try_flag_without_a_path_configures() {
        assert_eq!(parse(&["/try"]), Mode::Configure);
        assert_eq!(parse(&["/try:"]), Mode::Configure);
        assert_eq!(parse(&["/try", ""]), Mode::Configure);
    }

    #[test]
    fn unknown_flag_configures() {
        assert_eq!(parse(&["/zzz"]), Mode::Configure);
    }
}
