# aursavr

An efficient aurora screensaver for Windows.

![Aurora curtains drifting over a mountain ridge, in a time-lapse](https://raw.githubusercontent.com/wellsst/aursavr/main/docs/images/aurora.gif)

*A time-lapse at about six times real speed, with the Realistic look and the Rolling aurora dance. The default Calm dance is much subtler.*

It draws aurora over a starfield and a layered landscape horizon (pines, forest edge, lake shore, mountains or a flat snowfield). It is a single `.scr` written in Rust, rendered on the GPU with [wgpu](https://wgpu.rs), and built to cost as little as it can.

![Aurora over a lake](https://raw.githubusercontent.com/wellsst/aursavr/main/docs/images/lake.png)

## Install

Download the latest `.exe` from [Releases](https://github.com/wellsst/aursavr/releases), double-click it, and press **Set as my screensaver** at the top of the window. It installs for the current user only (no admin). Once it is installed you can delete the download.

To uninstall, run that file (or the screensaver's Settings in Windows) again and press **Uninstall**. Your settings in `%APPDATA%\aursavr` are kept.

The program is not code-signed, so Windows SmartScreen may warn the first time you run it.

If you prefer scripts, the release zip holds `install.ps1` and `uninstall.ps1`; see [docs/INSTALL.md](https://github.com/wellsst/aursavr/blob/main/docs/INSTALL.md). Once installed, you can try the screensaver and open its settings with:

```powershell
& "$env:LOCALAPPDATA\aursavr\aursavr.scr" /s    # any key or mouse movement exits
& "$env:LOCALAPPDATA\aursavr\aursavr.scr" /c    # settings, with a live preview
```

[docs/INSTALL.md](https://github.com/wellsst/aursavr/blob/main/docs/INSTALL.md) also covers troubleshooting, the `-System` install and building it yourself.

Needs Windows 10 or 11 and a GPU with Vulkan or DirectX 12 drivers. Without one it shows black screens that still exit on input, and says why in `%APPDATA%\aursavr\aursavr.log`.

## What it does

- **Two looks.** *Realistic* (the default) draws up to five independent aurora islands in a 3D sky, each born, drifting, curling and fading on its own timeline, with the aurora lighting the trees. *Efficient* is the cheap per-column look. On battery, Realistic is drawn as Efficient at a lower frame rate and resolution.
- **The time of year** (Realistic only, northern hemisphere). A cabin with a warm window from December to February, snow that settles through December and thins away in February, with spells of falling snow, fairy lights that build up night by night to Christmas and fade slowly away by 17 January, a second cabin that joins the first from 20 December to make a small Christmas village (chimney smoke, firelit windows glowing on the snow, golden stars on the trees a snowman and icicles under the eaves, with the Star of Bethlehem in the sky from Christmas Eve to Epiphany), Father Christmas's sleigh crossing the sky (every few minutes on Christmas Eve, and still now and then through the New Year to Twelfth Night) (its windows glow brighter each night to Christmas, then dim to nothing by 19 January), fireflies in summer, the cabin with jack-o’-lanterns and a few bats at Halloween, shooting stars all year, more of them on meteor shower nights, and fireworks that build from 21 December to a show on New Year’s Eve and Day, then die away by 11 January. On top of those, about thirty more festivals and seasons dress the cabin in their own light colours and window pictures, with hearts, lanterns, petals or leaves drifting through the sky and fireworks in their colours (Valentine's Day, St Patrick's Day, Easter, Mother's Day, Canada and Independence Day, Bastille Day, Diwali, Hanukkah, Lunar New Year, Holi, Eid, Mid-Autumn, Thanksgiving, Bonfire Night, Remembrance Day, Kwanzaa and more), an Easter rabbit and a Thanksgiving turkey that wander by, a copper moon in a lunar eclipse, and on quiet days the odd surprise: a comet, a fireball, an aeroplane, a flying saucer, a few lanterns or a ring round the moon. Turn it off with *Occasions* in the settings.
- **The night sky and its visitors** (Realistic only). The moon at the phase it really has, two planets among the stars, a faint Milky Way (dimmed by a bright moon), and a satellite that crosses the sky now and then, sometimes fading into the Earth�s shadow or flaring. Wildlife passes now and then too: geese in the migration seasons, an owl gliding by, a fox or deer walking the near ground, and a loon that dives on the lake in summer. Each has its own switch in the settings and none depends on Occasions.
- **A slow camera.** The sky and the far and middle land layers drift. The nearest trees stand still and now and then cross-fade to a new stretch of ground.
- **One aurora per monitor**, or blank the secondary monitors.
- **Settings** in a window with a live preview: palette (including custom colours), brightness, star density, horizon, aurora dance and detail, tree shape and light, occasions, the moon, planets, satellites, Milky Way and wildlife, motion and performance. They are stored in `%APPDATA%\aursavr\config.toml`.

## How much it costs

Measured as the process's GPU (3D engine) and CPU share on an Intel Core i9-13900HK with Iris Xe graphics, running full-screen on a 3440x1440 and a 1920x1080 display at a 30 fps cap:

| Look | GPU | CPU |
| --- | --- | --- |
| Efficient | about 17% | about 0.3% |
| Realistic (default) | about 21% | about 0.3% |

A newer or discrete GPU will read lower. How these were measured, and the caveats, are in [docs/MEASURING.md](https://github.com/wellsst/aursavr/blob/main/docs/MEASURING.md); what the project is aiming for is in [docs/SPEC.md](https://github.com/wellsst/aursavr/blob/main/docs/SPEC.md). The original goal for the Efficient look (about 5% GPU) is not met on these two large displays. The figures above were measured with default settings, before the time-of-year effects were added. One later reading of the full saver, in December with the lake horizon, Rich detail and the Rolling dance, was 27% to 34% GPU; the cause of that gap is not yet known.

## Build from source

You need the Rust toolchain from <https://rustup.rs>.

```powershell
cargo build --release --locked   # target\release\aursavr.exe
cargo test --locked              # unit tests and headless GPU render tests
powershell -ExecutionPolicy Bypass -File scripts\install.ps1   # build and install for the current user
```

`cargo run --release -- /s` runs the saver full-screen and `-- /c` opens settings. [CLAUDE.md](https://github.com/wellsst/aursavr/blob/main/CLAUDE.md) has the working notes: the rendering gotchas, how to measure, and the project's conventions.

## Contributing

Issues and pull requests are welcome. Efficiency is a feature here: a change that makes the saver cost more should say by how much, measured the way [docs/MEASURING.md](https://github.com/wellsst/aursavr/blob/main/docs/MEASURING.md) describes.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option. Unless you say otherwise, any contribution you submit for inclusion is dual-licensed as above, with no additional terms or conditions.

Third-party crates and bundled fonts are listed with their licenses in [THIRD-PARTY-LICENSES.md](THIRD-PARTY-LICENSES.md).
