# Installing aursavr

In the commands below, `aursavr.scr` stands for the installed file. In PowerShell run it as `& "$env:LOCALAPPDATA\aursavr\aursavr.scr" /s` (it is not on your PATH, and PowerShell does not expand `%LOCALAPPDATA%`).

## The easy way

Download the `.exe` from the repository's Releases page and double-click it. It opens the settings window; press **Set as my screensaver** at the top. That saves your settings, copies the program to `%LOCALAPPDATA%\aursavr\aursavr.scr` (no admin needed), selects it as your screensaver and prepares the graphics. Your idle time is left as it is, or set to 10 minutes if Windows has none. The download can then be deleted.

If the window reports a different copy installed (an older version, say), **Replace it with this one** updates it.

**Uninstall** in the same window removes the screensaver and keeps your settings. If you open the window from Screen Saver Settings, it is the installed file itself that is running, and Windows cannot delete a running program: it is renamed to `aursavr.old` in that folder, which you can delete after closing the window.

The **Licences** link shows the licences of aursavr and the libraries in it.

## From a release zip

Download the zip from the repository's Releases page and unzip it. It holds `aursavr.exe` next to `install.ps1` and `uninstall.ps1`; in PowerShell, from that folder:

```powershell
powershell -ExecutionPolicy Bypass -File install.ps1
```

The script sees `aursavr.exe` beside it, so it skips the build and installs that. Everything below about the switches and the after-install steps applies the same. To uninstall, run `uninstall.ps1` from the same folder (in a source checkout it is `scripts\uninstall.ps1`). If your browser marked the zip as downloaded from the internet, right-click it, choose Properties and tick Unblock before unzipping, or SmartScreen may block the saver.

## Prerequisites (building from source)

- Windows 10 or 11.
- The Rust toolchain (`cargo`), from <https://rustup.rs>. The script builds the release binary itself.

## Install from source

From the repository root, in PowerShell:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\install.ps1
```

This builds `target\release\aursavr.exe`, copies it to `%LOCALAPPDATA%\aursavr\aursavr.scr` (no admin needed) and makes it the current user's screensaver. Running it again overwrites the previous install.

At the end it runs the installed file once with `/warm`, which opens no window and builds the graphics shader so the first screensaver start is quick. On the reference machine it has taken about half a minute to four minutes when nothing was cached. After a graphics driver update the first start builds it again, on a black screen that still closes when you touch the mouse or keyboard.

**After installing, open Screen Saver Settings. If aursavr is not selected there, don't press OK or Apply in that dialog**: Windows may not list a saver installed outside System32, and what OK does in that case has not been tested here. It might switch your screensaver back to whatever the list shows. Use `aursavr.scr /c` for settings instead, or reinstall with `-System`.

If a Group Policy sets the screensaver (common on work machines), it overrides these per-user settings and the install has no visible effect.

| Switch | Effect |
| --- | --- |
| `-NoBuild` | Use the existing `target\release\aursavr.exe` instead of running `cargo build --release`. |
| `-Timeout <minutes>` | Also set the idle time before the saver starts, 1 to 9999 minutes. Otherwise your current timeout is kept. |
| `-System` | Install to `%WINDIR%\System32\aursavr.scr` instead (UAC prompt for the copy). |
| `-DryRun` | Print every action it would take, including registry old and new values, and change nothing. |
| `-Destination <dir>` | Install into `<dir>` for testing. The registry is untouched unless `-SetActive` is also given. |
| `-SetActive` | With `-Destination`: also make the installed saver the current user's screensaver. |

## Uninstall

```powershell
powershell -ExecutionPolicy Bypass -File scripts\uninstall.ps1
```

Removes the installed `.scr` and, if it was the active saver, clears `SCRNSAVE.EXE` and turns the saver off. It cannot restore the screensaver you had before installing; pick one again in Screen Saver Settings. Add `-System` to remove the System32 copy too. `-DryRun` and `-Destination <dir>` work as above (`-ClearActive` is the registry counterpart of `-SetActive`). Your config and log in `%APPDATA%\aursavr` are never deleted.

## Settings, trying it, files

- Change settings in Screen Saver Settings > Settings, or run `aursavr.scr /c`.
- Try it with `aursavr.scr /s`. Any key, mouse click, wheel, touch or a real mouse move exits.
- Config: `%APPDATA%\aursavr\config.toml`. Error log: `%APPDATA%\aursavr\aursavr.log`.

## Troubleshooting

- "In use" errors: the saver or its Settings window is holding the file. Close it and run the script again. The scripts never kill processes.
- If the saver exits at once or shows black, read `aursavr.log` first. Panics, a missing or software-only GPU (for example over Remote Desktop), and surface failures are all logged there.
- If one graphics backend misbehaves, set the `WGPU_BACKEND` environment variable to `vulkan` or `dx12` (wgpu's backend selector, read when the full-screen saver or the settings window starts). For example, `$env:WGPU_BACKEND = "dx12"; aursavr.scr /s`. To make it permanent, set it as a user environment variable. The small preview pane in the Screen Saver Settings dialog ignores it.
