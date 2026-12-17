# aursavr — spec

## Problem

A Windows screensaver that shows a realistic aurora over a starfield with a layered landscape horizon. It has a cheap Efficient look and a richer Realistic look, which is the default for capable PCs. Realistic is drawn as Efficient on battery, so a laptop is not drained.

## Users

Anyone on Windows 10 or 11. It was published as open source (MIT OR Apache-2.0) at https://github.com/wellsst/aursavr with v0.1.0, so nothing in it may hard-code anything personal to one machine.

## Scope (v1)

- Windows `.scr` screensaver that honours the standard arguments: `/s` (run), `/c` (configure), `/p <hwnd>` (preview pane).
- Scene: aurora over a starfield, with a layered, hazy landscape horizon (hills and trees, forest edge, lake shore, mountain ridges or snowfield). Two looks: **Efficient** (the original cheap per-column curtains) and **Realistic** (the default), which draws up to five independent aurora islands in a 3D sky, each with soft faded edges, born, drifting, curling or pulsing, and fading out on its own timeline.
- Occasions (Realistic only, `occasions = auto` by default, `off` to stop them; northern hemisphere). The date is the local one.
  - A cabin with a warm window and two small conifers stands on the nearest ground from 1 December to the end of February, moving only with the foreground's cross-fade. It is dim from 1 to 12 December and a little lower from 6 January.
  - Fairy lights on it: none to 12 December, more each night from the 13th to the 24th, all on the 25th and 26th, a little fewer each night to the 31st, then going out from 1 January, the last on the 5th.
  - Shooting stars all year, about one every five minutes on each screen, more often around the real meteor showers.
  - Fireworks around New Year, by date only (no midnight countdown): occasional small bursts low over the horizon from 21 December (about one every eight minutes on each screen), more and bigger each night (about one a minute on the 26th, two a minute on the 30th), a show on 31 December and 1 January (about one every five seconds, up to three at once, reaching about two thirds up the screen), then dying away the same way to 11 January. The land and the lake hide them.
  - Winter snow. Snow lies from 1 December (a dusting) to the end of February: it builds to full cover on 24 December, holds through January and thins away through February. The near ground turns pale, trees and the cabin stay dark under a thin cap, the distant hills turn paler and the lake stays open water. From 1 December to the end of February it also snows in spells: about four minutes in every quarter hour of the saver running, the first one to four minutes after it starts, on every screen at once, fading in and out. The snowfield horizon keeps its ground as it is and only gets the falling snow.
  - Fireflies in summer: a few from 1 June, the full number from 21 June to the end of July, thinning through August and gone on 1 September. About 24 on a 16:9 screen (32 on an ultrawide), about a quarter of them glowing at any moment: warm yellow-green points that wander slowly, just over the near ground (on the lake, only along the near bank), fading up and out every six to ten seconds. None on the snowfield horizon.
  - Halloween, 17 October to 6 November: the cabin comes out, with jack-o'-lanterns round it, one on the 17th, one more every two or three nights to six on the 30th, the seventh on the 31st, then one fewer each night until they are gone on 7 November. Their candles flicker and their faces show wherever a pumpkin is several pixels tall. A few small bats cross the sky around the 31st (none until about the 22nd, five on the night); they are dark shapes, so they show mostly against the aurora.
  - Later slices: wildlife.
- The moon (Realistic only; its own setting, `moon`, on by default, not part of Occasions). It hangs at the phase it really has on the local date, worked out from the date alone (mean lunar cycle from a known new moon; no network, no place; within about a day of the published new and full moons from 2000 to 2035), lit on the right while it waxes (northern hemisphere) and on the left while it wanes. Nothing is drawn within about a day of the new moon. It sits at a fixed place in the upper sky (a different place on each screen, chosen from the screen's seed) and so drifts with the stars; it does not rise or set. Its disc is about 4.4% of the screen's height across, pale with faint dark seas; a soft halo that grows with the phase lies over it and the sky around. The disc is drawn over the picture, so its dark side hides the stars and aurora behind it, and the land hides all of it. It is its own small draw like the shooting star, so with no moon (a new moon, Efficient, off) the shader does nothing for it. Not yet: moonlight on the land or a path on the lake, stars fading and the aurora dimming near a bright moon.
- A slow camera drift: the sky drifts, and the far and middle landscape layers shift against it and each other (far ridge slowest), with no repeated seam. The nearest layer (the foreground trees) does not move, since a slow creep made its thin treetops shimmer: it holds still for about four to six minutes at speed 1, then cross-fades over about 25 seconds to a different stretch of ground (the speed setting scales both). This is on by default, with an on/off toggle (off: nothing moves, no dissolve) and a speed setting. In a hold it costs what the old pan did, a per-column offset. During a fade (about 25 seconds in every five or six minutes) every land-band pixel between the two stretches' near outlines is shaded twice at full resolution, which a code review estimated at roughly 3% to 10% of the frame on the pines, lake and forest horizons (not measured); the pictures at a fade's two ends are the holds' own pictures, so there is no step.
- Multi-monitor: an independent aurora per screen, each with its own random seed. An option blanks secondary monitors.
- If the GPU is unavailable, or only a software (CPU) adapter is available, the saver shows black windows that still exit on input, and logs why, rather than exiting at once. *(A deliberate deviation from the plan's wording, which said to exit.)*
- Battery-aware: on battery it drops to a lower frame rate and resolution scale, and draws the Realistic look as Efficient. On mains power it uses the full settings. All of this follows the Battery-aware setting, and the power state is re-checked about every 10 seconds, so plugging in or unplugging switches the look live.
- Settings window with a live preview rendered by the same aurora renderer. Settings:
  - Look: colour palette (classic green/purple, all-green, blue/teal, custom), brightness, star density (default 0.3), horizon style (hills and trees, forest edge, lake shore, mountain ridges, snowfield; config names `pines`, `forest`, `lake`, `mountains`, `flat`), and Realism (`efficient` | `realistic`, default `realistic`). Custom colours are stored as sRGB in the config and decoded to linear when drawn.
  - Realistic only (greyed out otherwise): Moon (on/off), Aurora dance (`calm` wisps, default; `rolling` drifting islands; `substorm` bursts) and Aurora detail (`light`, `standard`, default; `rich`: one island fewer or more, with simpler or finer rays), Tree shape (`natural`, default: tiered, drooping, uneven conifers; `simple`: smooth cones) and Tree light (`off`; `soft`, default; `rich`: a rim of the aurora's colour along the near trees and mist low on the farther hills, stronger and wider on rich). Efficient, and the battery fallback to it, draw exactly the simple, unlit land.
  - Motion: aurora speed, intensity/waviness, camera movement on/off and speed.
  - Performance: frame-rate cap, resolution scale, battery behaviour (on/off, battery frame rate), blank secondary monitors.
  - Reset to defaults.
- Config stored in `%APPDATA%\aursavr\config.toml` (no registry).
- Install from the program itself: the downloaded `.exe` opens the settings window, whose banner offers **Set as my screensaver** (saves the settings, copies itself to `%LOCALAPPDATA%\aursavr\aursavr.scr`, selects it, prepares the graphics), **Replace it with this one** when a different copy is installed, and **Uninstall**. Per user, no admin. The licence texts are inside the program. The PowerShell scripts remain, for the zip and for building from source.

## Efficiency targets (what "done" means)

Measured with the counter script in `docs/MEASURING.md` on the reference machine (Task Manager can't be watched while the saver covers the screens), running full-screen with the default settings.

- Two looks, two budgets. The **Efficient** look keeps the original target: GPU about 5% or less, CPU about 2% or less (a starting guess to be confirmed or tightened on real hardware). The **Realistic** look is the default and is allowed to cost more; on battery it is drawn as Efficient. There is no agreed GPU target for Realistic yet (the owner's decision, below).
- Defaults: 30 fps cap, with the aurora rendered at reduced resolution and upscaled. `resolution_scale` is the scale on a 1080p screen. A bigger screen renders no more offscreen pixels than a 1080p screen would, and never below scale 0.25.
- Reference/test machine: Intel Core i9-13900HK, Intel Iris Xe integrated graphics (about 2 GB shared). Its real displays are a 3440×1440 (59 Hz) primary and a 1920×1080 secondary, not a single 1080p screen. The weak GPU makes it a good worst-case test.
- Measured (`docs/MEASURING.md`; both screens, 30 fps, mains, full-screen):
  - CPU is about 0.3% in every mode (met).
  - GPU, Efficient: about 17% (2026-12-14: three runs 17.1%, 17.9% and 15.5%), so the 5% target is **not met**. The same session's old build, before the land was drawn at full resolution (below), read 13.3% (13.8%, 13.6%, 12.5%); another pair read 13.4% against 17.2%. Presenting and upscaling alone cost about 8% at 30 fps on these displays. Its battery profile at 15 fps read about 3% (about 6% scaled to a full 15 fps), measured before the crisp land.
  - GPU, Realistic at the default (Calm wisps, Standard detail): about 20.6% (20.7%, 21.0% and 20.1%), against 17.3% (17.0%, 18.5%, 16.5%) for the old build in the same session. Both delivered about 59 frames/s in total across the two screens (60 at the cap). Before the loops were unrolled it measured Calm about 20% and Drifting islands and Substorm about 25%.
  - Real saver on 2026-12-17 (the author's settings: lake, Rich detail, Rolling; December's effects on): 27% to 34% over three samples, CPU 0.3%, delivered frames not known. That is well above the 20.6% above, which was default settings before any effects. The headless bench flat out on the lake puts neither cause at more than a few percent of the work in a frame (1.75 ms with default detail and dance on 31 October, 1.82 with the author's and no effects, 1.90 with them on 17 December), so the gap is unexplained and needs a controlled run of the real saver.
  - Not measured: the still foreground and its dissolve (2026-12-14). A hold should cost what the old pan did; a fade shades the band between the two near outlines twice (a code review estimated 3% to 10% of the frame's pixels) for about 25 seconds in every five or six minutes. Measure both (a high camera speed keeps the saver in a fade) with the owner present before calling the work done.
  - Not measured on the current build: Drifting islands, Substorm, the Light and Rich detail levels, and the battery fallback on a real battery.
- Decision (owner, 2026-12-14): draw the land at full resolution instead of upscaling it with the sky, because the upscaled land looked chunky on the 3440×1440 screen (scale 0.32, so about 3× magnified). Cost accepted: about +3.5 to +4 GPU points on both looks at full rate (Efficient about 13% to 17%, Realistic about 17% to 21%). Shading only the land's outlines at full resolution (the vertex stage hands each layer's colour down) recovered nothing measurable at full rate. See `docs/MEASURING.md` for where the cost is.
- Open (the owner's decision): set the Efficient mains target at about 17% for this two-monitor setup, or lower the default to 20 fps (about 8–9% before the crisp land; not re-measured); and choose a GPU budget for Realistic (the default, Calm wisps at Standard detail, is about 21% today).

## Non-goals (v1)

- An MSI or other installer, and a Microsoft Store listing.
- macOS or Linux.
- Audio.
- Any scene other than sky plus horizon.

## Approach and risks

- Render the sky and aurora with a WGSL fragment shader at reduced resolution, then upscale. Aurora is soft, so this costs little visually. The land (the layered horizon) is drawn over it in the final pass at the screen's own resolution, so spires and tree lines stay crisp; see the decision below.
- Biggest risk: embedding the wgpu preview inside the egui settings window and the small Windows preview pane (`/p`). Prototype this first.
- Second risk: GPU/CPU use on the integrated GPU, so measure early and often.

## Roadmap ideas (not v1)

- A fuller lake scene: the Lake shore horizon has a faint mirror of the aurora; a proper reflection (ripples, moving highlights) is not done.
- The moon's light on the land and the lake, and a bright moon washing out stars and dimming the aurora.
- A sky driven by real location and time, so it matches tonight.
- Aurora intensity that follows the live space-weather (Kp) index.
- Weather: clouds, and a snowfall option.
- A proper installer, and a Microsoft Store listing, if it is shared publicly.

## Open questions

- A cold build of the shader (a new build, or the graphics driver's cache cleared) takes 45 to 60 seconds on the reference machine (measured 2026-12-16: about 62 s before occasions, 44 s with them). The saver now builds it on a second thread: the screens are black and input ends the saver at once (before 2026-12-16 the windows stopped responding and Windows marked them "not responding"). `install.ps1` runs `aursavr.scr /warm` so that the first start after an install is quick. Still slow: the first start after a graphics driver update, and `/p` and `/c`, which still build on their window's thread.
- The moon's cost is not measured on the real saver (2026-12-17). It is one small quad (about 18 radii across, so about 0.4 of the screen's height) with no noise lookups, only while it shows, and with it off the picture is byte-identical to the build before it. Measure the real saver with `AURSAVR_MOON=0.5`, with the owner present. Cold shader build, the dump example at 640�360 with a shader literal changed each time (alternating builds): the build before the moon 4.1 s and 9.3 s, with the moon 8.1 s and 10.8 s. That is too noisy to show a difference, and far under the 45 to 60 s the saver's own build takes, so it has not been shown that the moon adds nothing: time the saver's first start with a changed literal.
- The cost of occasions is not measured. Measure the real saver with `AURSAVR_DATE=12-25`. The same goes for the shooting star's and the fireworks' own draws (small rectangles at full resolution, only while one shows); measure fireworks at their peak with `AURSAVR_DATE=12-31`. Snow has only been compared on the headless bench (2026-12-16, both screen sizes, Christmas Day, six 30 s runs each against the build before it): 19.7% against 18.8% GPU between spells and 19.3% against 19.0% while snowing, with single runs varying by about a point. The aurora is therefore not trimmed for it. The bench has missed a 3 to 4 point rise before, so this needs the real saver too. Fireflies (2026-12-17, July date, headless bench flat out, six alternating 20 s runs each): 1.92 ms per frame against 1.91 without them on the pines and 2.13 against 2.13 on the lake, so no measurable cost; the real saver is unmeasured for them as well. Halloween (2026-12-17, 31 October, lake, the same method): 1.82 ms per frame against 1.75 on the build before it, which has no cabin that day, so about 0.4 of a GPU point for cabin, pumpkins and bats together. A full cold shader build took 21 to 22 s against 20 to 21 s.

- Exact crate APIs (`wgpu`, `winit`, `egui`/`eframe`, `windows`) are to be checked against the installed versions before coding. Do not rely on memory.
- ~~Does the `/p` preview pane need a separate lightweight render path?~~ No (a spike during v1): the shared renderer in a winit child window of the `/p` HWND, at 15 fps, measured about 1% GPU (3D engine) and about 0.25 CPU-seconds per 10 s in a debug build. At scale 0.25 the 152×112 pane renders at only 38×28 pixels and looks blocky, so use scale 0.5–1.0 there; the pane is so small that this is still cheap.
- Final default palette and horizon style, and whether the default Realistic look (Calm wisps, Standard detail) is the right opening look.
