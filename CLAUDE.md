# CLAUDE.md

Guidance for Claude Code (and humans) working in this repository.

## What this is

Windows aurora screensaver (`.scr`): aurora islands over a starfield with a layered landscape horizon. The sky and the far and middle land layers drift slowly; the nearest trees stand still and now and then cross-fade to a new stretch of ground (a slow creep made their thin treetops shimmer). It defaults to the richer Realistic look, which costs a few GPU points more than the cheap Efficient look (full-screen on the reference machine: about 21% against about 17%); on battery it falls back to Efficient. Efficiency stays a requirement: measure it, and keep Efficient cheap. See `docs/SPEC.md` for scope and the efficiency targets.

## Stack

Confirmed by the author (versions are the latest stable seen on crates.io on 2026-12-12; check the installed version and its docs before using any API):

- Rust (cargo/rustc 1.96.1), producing a single `.scr` executable.
- `wgpu` 30.x (NOT 31: `egui-wgpu` 0.38 depends on `wgpu ^30.0`, and the settings preview must share one wgpu): rendering, with a WGSL fragment shader (`src/render/aurora.wgsl`). wgpu picks the backend (Vulkan on the reference machine); `WGPU_BACKEND` overrides it.
- `winit` 0.30.x: fullscreen windows, one per monitor.
- `windows` 0.101.x: screensaver args (`/s`, `/c`, `/p`), power/battery state.
- `egui` / `eframe` 0.38.x: settings window, with a live preview from the same renderer.
- `serde` + `toml`: config at `%APPDATA%\aursavr\config.toml`.
- Install from the settings window's banner (`src/install.rs`, `src/install_ui.rs`), with PowerShell scripts doing the same for source builds. No separate installer program.

Reference/test machine: Intel Core i9-13900HK, Intel Iris Xe integrated GPU, with a 3440x1440 primary and a 1920x1080 secondary display. Measure efficiency on it.

## Running it

- Saver: `cargo run --release -- /s`. Settings: `cargo run --release -- /c`. Both take over the screen or open a window, so don't run them on a machine someone is using. The settings window's "Preview full screen" button starts `aursavr /try <file>` (`src/tryout.rs`): the saver full screen with the window's unsaved settings, battery ignored; it takes the screen too, and `take_config` only ever deletes its own hand-over file in the temp folder.
- Install (per user, no admin): `scripts/install.ps1`; see `docs/INSTALL.md`. `-DryRun` and `-Destination <dir>` test it without touching the real install.
- Measuring GPU/CPU: `docs/MEASURING.md` (real saver plus the headless `bench` example).
- A running `aursavr.exe` is locked on Windows: to keep a settings window or saver open while rebuilding, run a copy of `target\release\aursavr.exe` from another folder.
- Before a full-screen measurement: check `Get-Process LogonUI` (a locked session throttles presents to ~10 fps), keep hands off (a mouse move over ~10 px ends the run), and confirm delivered frames (~59/s total at a 30 fps cap on two screens). The headless `bench` is only for relative comparisons: it missed a 3-4 point GPU rise on the Iris Xe, so confirm with the real saver.
- Nobody at the machine means sleeping displays, and those throttle presents to about 25 frames/s in total, like a lock. Half-rate A/B comparisons mislead (a +1.3 gap read +3.5 at full rate), so measure with the user present and check delivered frames first.
- A baseline build of a same-named package at another path (for example a `git archive` export) is treated as fresh and reuses the new build. Give it its own `CARGO_TARGET_DIR`.
- The bench needs `AURSAVR_REALISM=0` to measure Efficient, because Realistic is the default; `1` forces Realistic.
- Errors and panics are appended to `%APPDATA%\aursavr\aursavr.log`.

## Conventions

- Tests: `cargo test` (unit tests in each module; headless GPU render tests in `tests/render.rs`). Keep `cargo build --release` and `cargo build --release --examples` warning-free.
- Never state a crate API from memory. Check the installed version's docs or source first.
- Efficiency is a feature: measure GPU/CPU with the counter script in `docs/MEASURING.md` (Task Manager can't be watched while the saver runs) against the targets in `docs/SPEC.md` before calling work done.
- Commits: small, one change each, imperative subject line.
- Releasing (only when the user asks to merge and release): bump `version` in `Cargo.toml` as its own commit, then `cargo update --workspace --offline` and `python -I scripts/third-party.py`, then `AURSAVR_REQUIRE_GPU=1 cargo test --locked` (without that variable the GPU tests skip silently when there is no adapter). `scripts/release.ps1` builds into `target-release` with paths remapped, scans the exe, and writes `dist\aursavr-v<ver>-windows-x64.exe` and `.zip`, each with a `.sha256`. It overwrites same-version files in `dist\`, and `-SkipBuild` repackages the old build, so never run it just to look. Publish with `gh release create v<ver> <the 4 files> --target <full sha> --title "aursavr <ver>" --notes-file <file>` (notes in a file: they are full of backticks), put the two hashes in the notes, then download the assets and `sha256sum -c`. To update the user's install, copy the released exe over `%LOCALAPPDATA%\aursavr\aursavr.scr` (leave the registry and timeout alone) and run it with `/warm`.
- `src/install.rs` takes its folder and its registry as parameters; its tests use a scratch folder, a fake registry and a throwaway `HKCU` key. Never test against the real install or click the real Uninstall. The banner is added only by `SettingsApp::with_installer`, so the headless `embed` example (`cargo run --release --example embed -- <dir>`, which renders the settings window to PNGs) and the unit tests never touch the registry.
- Keep `docs/SPEC.md` current when scope changes; it is the source of truth for what "done" means.
- Line endings are mixed (most `.rs` are CRLF, `aurora.wgsl` is LF): match each file's endings in multi-line edits.
- The trunk is `main` on GitHub (`wellsst/aursavr`). Feature branches are local and merge into `main`. The public history starts at the first release; earlier history was dropped before publishing.

## Rendering gotchas

- WGSL errors only surface at runtime (`Renderer::new` builds the shader), so run `cargo test` or the dump example after every shader edit. Look at output with `AURSAVR_REALISM=1 cargo run --release --example dump -- <dir> 1920 1080 0.5` and open the PNGs.
- `Uniforms` in `src/render/mod.rs` and `aurora.wgsl` must match exactly, padding included. On Windows wgpu 30 compiles WGSL through FXC, where unrolled loops are much cheaper than rolled ones.
- A cold shader build takes 45-60 s on the Iris Xe (Vulkan); the driver's cache hides it. Every call of `land_height` is inlined, so one more call site can add tens of seconds (81 s was seen): in `fs_columns`, work each height out once. To time it, change a shader literal (`9001u`), build the `dump` example and time its first run.
- Never do slow GPU work on a thread that owns windows: after 5 s without messages Windows calls them "not responding". The saver builds its renderers on `aursavr-build` and leaves the surfaces unconfigured until then; the settings window builds its preview shader on `aursavr-preview` and shows "Preparing the preview" until `preview_ready`; `/warm` (run by `install.ps1`) fills the driver's cache. To watch a saver run without it taking the screen, start it on a separate, never-shown desktop (`CreateDesktopW` plus `STARTUPINFO.lpDesktop`).
- Occasions: `calendar.rs` turns a date into strengths, `meteor.rs`, `fireworks.rs` and `snow.rs` schedule shooting stars, bursts and snowfall (fireflies, pumpkins and bats are all in the shader), and `scene::decorate` puts them into `SceneParams` (Realistic only). `AURSAVR_DATE=MM-DD` overrides today's date for the saver, `dump` and `bench`; `AURSAVR_METEOR=1` puts a shooting star in a `dump`, `AURSAVR_FIREWORKS=1` three bursts, `AURSAVR_SNOW=0.7` lays that much snow and makes it snow, `AURSAVR_FIREFLIES=1` lets the fireflies out.
- Anything finer than a sky pixel (the sky is enlarged about 3× on a big screen) gets its own small draw over the finished picture, as shooting stars (`vs_meteor`), fireworks (`vs_burst`), snowflakes and fireflies do: it stays sharp and adds nothing to the other shaders' build time. They blend as light (screen blend) and use `land_hides` to go behind the land.
- The moon (`moon.rs`, `add_moon` in `scene.rs`, `vs_moon` in the shader) is separate from Occasions: its own `Config::moon`, and the phase comes from `calendar::today_moon()`. `AURSAVR_MOON=0..1` forces a phase (0.5 full, 0.25 waxing quarter) for the saver, `dump` and `bench`; `AURSAVR_DATE` alone gives that date's phase in the current year. The disc is laid over the picture with a premultiplied "over" blend (alpha is how much it hides), the halo adds light; the sky pass is untouched. It stays at a fixed place in sky coordinates, so `moon_center` in the shader is the inverse of `sky_pos`: change one and the other follows.
- Planets (`planets.rs`, `add_planets` in `scene.rs`, `vs_planet` in the shader) have their own `Config::planets`. Decorative: two seeded, steady points at fixed sky places (`sky_to_screen` in the shader is the moon's placement made shared, and `moon_center` calls it), kept clear of the moon on the CPU. `AURSAVR_PLANETS=1` shows them in a `dump` or the bench; light is gamma-stretched by `encode`, so a long faint glow tail shows as a disc: keep the halo tight.
- Satellites (`satellite.rs`, `add_satellites` in `scene.rs`) and the Milky Way (`milkyway.rs`, `add_milky_way`) have their own `Config::satellites` and `Config::milky_way`. The satellite is a third point in the planets' quad shader (`planet_c`, kind 5; the planets' draw is 18 vertices, and a point with no size is degenerate), scheduled on the CPU like a shooting star. The Milky Way is `fs_milky`, a pass over the offscreen sky texture after the aurora (`LoadOp::Load`, the `screen` blend, the aurora's bind group), so it costs by the sky's pixels and the land covers it; its strength carries the moon's dimming, so call `add_milky_way` after `add_moon`. `encode` stretches faint light a lot (a Gaussian tail 2 sigma out still reads a third as bright), so judge widths in a dump, not by the formula. `AURSAVR_MILKYWAY=1` and `AURSAVR_SATELLITE=<glow>` (0.65 is steady) show them in a `dump`, `AURSAVR_MILKYWAY=1` and `AURSAVR_SATELLITE=1` in the bench.
- Wildlife (`wildlife.rs`, `add_wildlife` in `scene.rs`, `vs_goose` in the shader) is separate from Occasions like the moon: its own `Config::wildlife`, and `calendar::Occasion::geese_per_hour` gives the season's rate. A flock is scheduled on the CPU (a pure function of time and seed) and sent as uniforms, so it does not need `loop_clock`. `AURSAVR_GEESE=1` puts a flock in a `dump`, `AURSAVR_LOON=<y>[,<sunk>]` a loon on a lake (the loon is drawn once, as `vs_loon`, and hides behind the near bank by the column from `land_tops_at`, blended by the foreground fade), `AURSAVR_OWL=1` an owl (a flock of one, `Flock::owl`, sharing the geese's quad), `AURSAVR_DEER=1` or `AURSAVR_FOX=1` a walker on the near ground (`AURSAVR_VISITOR_X` places it); the walker is drawn once per stretch of near ground (`vs_visitor`, like the pumpkins) and dissolves with the foreground fade; `AURSAVR_DATE=04-05` lets them out on their own. Each new animal needs its own `SceneParams` field, and `SceneParams` is built by hand in `scene_params`, `examples/dump.rs`, `tests/render.rs` and `render/islands.rs`.
- A new `Config` field must also go in the `take!` list in `Config::load_from`, or it saves but never loads.
- The Christmas village (`village` in `calendar.rs`, `lodge_*` and `decorate_lodge` in the shader) is a second cabin built like the first: part of the near outline (`near_land` widens the clearing to cover both yards), painted by `decorate_lodge`, with its own vertex output (`lodge`, location 11) for both stretches of the cross-fade. `u.village` is the strength of its windows, and it only shows with `window > 0`. `lodge_x` puts it about 0.2 from the cabin, outward if it fits on screen. With `village = 0` the picture is byte-identical to before, so prove changes with a non-village date such as `AURSAVR_DATE=12-10`; `12-25` shows it.
- Father Christmas's sleigh (`wildlife::sleigh`, `Occasion::sleigh_per_hour`, `sleigh_vertex` and `sleigh_pixel` in the shader) is a flock with `Flock::sleigh` set (uniform `flock_more.w`): the goose draw's seven quads are the sleigh and six reindeer (the ground deer's `deer_sd`), the leader's red nose and the dust are light (alpha 0). `decorate` sets it (an occasion), and `add_wildlife` keeps it and lets nothing else fly with it. `AURSAVR_SLEIGH=<progress>` puts it in a `dump`.
- The land is drawn at the target's own resolution in the final pass (sky offscreen at low resolution, land band over it). `LAND_STRIPS` is declared in `aurora.wgsl` and `mod.rs` and a test keeps them equal; the columns texture is `max(target width, offscreen width)` wide (rows 0-3 sky, 4-5 land, 6-7 the near ground under the trees, for snow).
- To prove a shader change leaves the picture alone, render the old shader (`git show HEAD:src/render/aurora.wgsl`) and the new one with the identical `dump` command and compare. Old reference images may have used other parameters. A 3440×1440 PNG diff in PowerShell takes minutes, so run several in parallel.
- To revert a temporary edit (a diagnostic variant), `cp` the saved copy back: `git stash pop` and `git checkout` rewrite working-tree line endings under autocrlf.
- The README GIF (`docs/images/aurora.gif`) is a 96-frame time-lapse from the dump example. Render a sheet with `AURSAVR_REALISM=1 AURSAVR_DANCE=1 AURSAVR_STARS=0.3 AURSAVR_CAMSPEED=1 AURSAVR_STRIP=20,0.5,96,2,1 cargo run --release --example dump -- <dir> 960 540 0.5`, then cut it into frames with ffmpeg, decoding the sheet once: `ffmpeg -framerate 12 -i <sheet>.png -vf "loop=loop=95:size=1:start=0,crop=960:540:mod(n\,4)*960:floor(n/4)*540,scale=640:-1:flags=lanczos,split[a][b];[a]palettegen=stats_mode=diff:max_colors=128[p];[b][p]paletteuse=dither=bayer:bayer_scale=5:diff_mode=rectangle" -frames:v 96 aurora.gif`. Do not use `-loop 1` on the input: it re-decodes the huge sheet per frame and used about 7 GB.
- Look settings: `Realism` (efficient | realistic), `Dance`, `Detail`, `TreeShape` (simple | natural), `TreeLight` (off | soft | rich); all but `Realism` are Realistic only, and the shader gates the tree ones on `u.realism == 1u`. On battery, `power::effective_profile` draws Realistic as Efficient.

## How to work here

- Read this file and `docs/SPEC.md` first.
- Write a failing test before behaviour changes.
- Ask before adding a dependency or changing the stack.

## codeagnt

- Work items live in `.codeagnt/queue/` as markdown files with a `state:` frontmatter field.
- This file is the default foundation doc read at the start of every picked-up task.
