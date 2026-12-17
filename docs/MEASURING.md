# Measuring GPU and CPU use

How to check aursavr against the efficiency targets in `docs/SPEC.md`, and the numbers last measured.

## What to read

Settle 2 minutes before sampling (integrated GPU clocks ramp up and down); 5 s sufficed on this machine.

The targets are Task Manager's figures for `aursavr.exe` on the Details tab: the **GPU** column (its busiest engine, which is 3D here) and **CPU**. Measure on mains and on battery; on battery the default profile drops to 15 fps and scale 0.35.

Task Manager cannot be watched while the saver runs, because the saver covers every screen and any key or click ends it. The script below reads the same performance counters while the saver runs, after the settle above.

## Counter script (what the numbers below come from)

Run the saver for a fixed time and sample the Windows performance counters once a second:

```powershell
$p = Start-Process target\release\aursavr.exe -ArgumentList '/s' -PassThru -RedirectStandardError err.txt
Start-Sleep 5                                     # let it settle
$proc = Get-Process -Id $p.Id; $cpu0 = $proc.TotalProcessorTime.TotalSeconds; $t0 = Get-Date
$gpu = 1..30 | ForEach-Object {                   # Get-Counter takes about 1 s per sample
    $s = Get-Counter '\GPU Engine(*engtype_3D)\Utilization Percentage'
    ($s.CounterSamples | Where-Object InstanceName -like "pid_$($p.Id)_*" |
        Measure-Object CookedValue -Sum).Sum
}
$proc.Refresh(); $cpu = $proc.TotalProcessorTime.TotalSeconds - $cpu0
$wall = ((Get-Date) - $t0).TotalSeconds
$null = $proc.CloseMainWindow(); $null = $proc.WaitForExit(8000)   # WM_CLOSE: prints the frame count
$gpu | Measure-Object -Average -Minimum -Maximum
'CPU {0:N2}% of the machine' -f (100 * $cpu / $wall / [Environment]::ProcessorCount)
Get-Content err.txt                               # screens, backend, fps, frames presented
```

- **GPU:** the sum, over the process's 3D engine instances, of `\GPU Engine(pid_<PID>_*engtype_3D)\Utilization Percentage`. That is what Task Manager shows as the process's GPU when 3D is its busiest engine. Summing all processes' 3D instances (`*engtype_3D`) as well shows what the compositor (`dwm.exe`) adds.
- **CPU:** process CPU time over wall time, divided by the logical core count (20 here). Task Manager's CPU column uses the same scale.
- **Frames:** the saver writes `N frames presented in T s` to stderr when it closes normally. Divide by the number of rendered screens. Always check this. A run that delivered fewer frames looks cheaper than it is.
- To try a config without touching your own, point `APPDATA` at a scratch folder holding `aursavr\config.toml` before starting the saver.
- Take at least 3 samples of 30 s per configuration and report the range. Also sample the idle machine (no saver) for a baseline.

### Headless bench (for comparing renderer changes)

`cargo run --release --example bench -- [seconds] [fps] [scale] [WxH ...]` renders into offscreen targets (default 3440x1440 and 1920x1080, budgeted as the saver does) at an exact frame rate, with no window and no present. Sample its process with the same counters. Its frame rate is exact and nothing outside the process can throttle it, so it is the stable way to compare shader or renderer changes. It leaves out the present cost, so it reads lower than the real saver. It follows the config defaults, so it benches the Realistic look: set `AURSAVR_REALISM=0` to bench Efficient, and `AURSAVR_DANCE=0|1|2` (Calm, Rolling, Substorm) to pick the Realistic motion style. The bench ignores the calendar unless `AURSAVR_DATE=MM-DD` names a day; the real saver follows today's date unless that variable names another, so set `$env:AURSAVR_DATE = '12-25'` to measure the fullest scene.

For a cost too small for the counters to show (single runs of the paced bench have read anywhere from 7% to 20% GPU for the same build), give the bench an fps it cannot reach (`bench -- 20 1000`) and compare the "ms per frame" it prints, alternating the two builds over about six runs each.

## Caveats

- **Locked session or sleeping displays.** While the session is locked (`LogonUI.exe` running), `Fifo` presents are throttled to about 11–14 fps per screen, and the numbers drop with them. Check the frame count. A diagnostic build with a no-vsync present mode delivers about 27 fps per screen even when locked, and read the same as the unlocked `Fifo` build (about 12–13%), so it is a usable stand-in. The shipped saver always uses `Fifo`.
- **Low caps undershoot while locked.** In a locked session, frame caps of 15 and 20 delivered only about 55–75% of the cap. This happened in the saver and also in the headless bench, whose pacing is a plain `thread::sleep`, so it looks like Windows throttling timers for a background process. In the one unlocked bench run, 20 fps came out exact. Compare runs per delivered frame, or measure unlocked.
- **Monitor topology changes.** If a display sleeps or wakes during startup, the saver can start with fewer screens (a monitor whose handle Windows no longer recognises is skipped and logged; builds before this fix panicked with "Invalid monitor handle"). Discard such samples; the startup line says how many screens were rendered.
- **Low GPU clocks.** At light load the Iris Xe runs at a low clock, so the same work reads as a higher utilisation than it would at full clock. Utilisation is not linear in work, and individual 1 s samples swing by several points. Use averages over 30 s.
- **Other GPU users.** The all-process 3D sum includes everything else running. Compare the saver's own `pid_<PID>` share.

## Results

Measured on 2026-12-12 on the reference machine: Intel Core i9-13900HK with Intel Iris Xe (Vulkan backend). The displays are a **3440×1440 (59 Hz) primary and a 1920×1080 secondary**, not the single 1080p screen the spec assumed. Release builds, default config unless noted. The idle machine's 3D engine reads about 0.5–0.9% in total.

These runs are of the **Efficient look**, which was the only look at the time (Realistic came later), and they predate the crisp land below, so today's Efficient figure is about 3.5 to 4 points higher. "Before" is the build before three changes, and "After" is the build with them: lossless shader gates, the per-column pre-pass and the 1080p pixel budget.

### Real saver, GPU (3D engine) and CPU for `aursavr.exe`

| Config | Before | After | Delivered fps per screen | CPU | Conditions |
| --- | --- | --- | --- | --- | --- |
| Efficient, defaults (30 fps, scale 0.5), both screens | 26.0% (1 run) | 12.4–13.3% (4 runs of about 20 s, after a 5 s settle) | 29.6 | 0.25–0.28% | unlocked, `Fifo` |
| No aurora at all (blit + present only) | 8.2% | – | 29.6 | 0.27% | unlocked, `Fifo` |
| Efficient, defaults, both screens | 30.2–35.7% | 10.7–11.7% | about 25 | 0.16–0.23% | locked, no-vsync stand-in, 3 × 30 s |
| `blank_secondary = true` | – | 5.0–8.1% | about 24 (1 screen) | 0.09–0.14% | locked, no-vsync, 3 × 30 s |
| Battery profile (`fps_cap = 15`, scale 0.35) | – | 2.8–3.1% | about 7.7 (cap 15) | 0.06–0.08% | locked, no-vsync, 3 × 30 s |
| `fps_cap = 20` | – | 6.2–6.4% (2 valid runs) | about 14 (cap 20) | 0.12–0.16% | locked, no-vsync |
| `fps_cap = 15` | – | 3.8–3.9% | about 8.4 (cap 15) | 0.07–0.10% | locked, no-vsync, 3 × 30 s |
| Clear-only present (no scene, no blit) | – | 4.0–4.4% | about 27 | 0.13–0.16% | locked, no-vsync |

While the session was locked, runs at caps below 30 delivered well under their cap (see Caveats), so the 15 and 20 fps rows read low. Scaled to the full cap they would be roughly 6–7% (15 fps) and 8–9% (20 fps).

### Headless bench, both screens' sizes, exact frame rate, no present

| Build | 30 fps, scale 0.5 |
| --- | --- |
| Before | 36% |
| + skip horizon and ray work where it cannot show (lossless) | 23% |
| + per-column pre-pass (lossless) | 13% |
| + 1080p pixel budget | 10.4–10.8% |
| Trivial scene (constant colour), blit only | 4.7–5.3% |

The final build reads 3.4% at 15 fps / scale 0.5 and 2.8% for the battery profile, though those two runs delivered only about 10 fps. A single 1920×1080 target at 30 fps reads 4.8% after and 11.3% before.

### Verdict

- **CPU** is well inside the target, at 0.3% or less.
- **GPU on mains** misses the target on this two-monitor ultrawide setup: about 12–13% for the Efficient look at 30 fps in the 2026-12-12 runs, down from 26–36% (the crisp land below raised this to about 17%, and the Realistic default is about 21%).
  - The floor alone is about 8% at 30 fps. That is presenting two swapchains (about 4%) plus the full-resolution upscale (about 3%). So no shader change can reach 5% at 30 fps on these displays.
- **GPU on battery** (15 fps, Efficient look) is near the target. **A single 1080p screen** at 30 fps is about 5% of rendering on the bench, plus its present.

### Crisp land (2026-12-14)

The land was drawn at the screen's own resolution instead of upscaled with the sky. Both monitors, 30 fps, mains, full-screen, three runs each with the first (warm-up) arm dropped, old and new alternating in one session, about 59 frames/s delivered in total:

| Look | Before (land upscaled with the sky) | After (land at full resolution) |
| --- | --- | --- |
| Efficient | 13.3% (13.8, 13.6, 12.5) | 16.8% (17.1, 17.9, 15.5) |
| Realistic (Calm, Standard) | 17.3% (17.0, 18.5, 16.5) | 20.6% (20.7, 21.0, 20.1) |

Where the cost sits, Efficient at full rate, from builds that each remove one part of the new final pass (a 1.0-point difference is about the noise):

| Build | GPU |
| --- | --- |
| Old | 13.4% |
| New, land band not drawn at all | 13.3% |
| New, band drawn but every pixel only samples the sky | 14.4% (two runs) |
| New | 17.2% |

- Nothing outside the land band costs anything measurable: not the wider columns pass, the strip setup, nor the sky pass's skip test.
- Drawing the band as a plain sky sample is about +1. Shading the land on top is about +3, even though most band pixels take a trivial path (one texture load and a dither). Whether the outline pixels (shaded together with their neighbours) or that trivial path is the cost was not separated.
- Earlier attempts to claw it back, at full rate: drawing the land inside the main upscale pass cost +4.7 on Efficient; folding it into the columns pass and making solid ground cheap brought that to +3.9 (Realistic +3.4); handing each layer's colour down from the vertex stage, so only pixels within 4 px of an outline do the full blend, brought it to +3.5 (Realistic +3.3), which is within the noise.
- **Half-rate runs mislead.** Whenever the displays slept (you were away, so frames dropped to about 25/s in total instead of 59), comparisons looked better than at full rate (the final change read +1.3 on Efficient at half rate and +3.5 at full rate), and a split of the cost measured there (about 70% in the band's per-pixel work) did not hold. Check the delivered frame count before reading any comparison, and take measurements with someone at the machine.

### With the occasions (2026-12-17)

- **Headless bench, flat out, lake horizon** (both screens' sizes, "ms per frame"): 1.75 with default detail and dance on 31 October, 1.82 with the author's settings (Rich detail, Rolling) and no effects, and 1.90 with those settings on 17 December. Neither the settings nor the effects account for more than a few percent of the work in a frame.
- **Real saver** with the author's settings and December's effects: 27% to 34% GPU over three samples, CPU 0.3%, delivered frames not recorded. This is well above the 20.6% measured at default settings before the effects. The bench does not explain the gap, so it needs a controlled run: screens awake, hands off, delivered frames checked.

### With the moon, planets and wildlife (2026-12-18)

Headless bench, lake horizon on 15 July, Rich detail, Rolling, both screens' sizes, flat out (`bench -- 8 1000`), seven runs per arm with the order rotated each round, median "ms per frame": v0.3.0 2.15; the current build with none of the new things 2.10; `AURSAVR_PLANETS=1` 2.16; `AURSAVR_MOON=0.5` 2.11; `AURSAVR_SCENE=loon` 2.10; `AURSAVR_SCENE=deer` 2.17; planets, moon and loon together 2.20. All within about 0.1 ms of each other, so no cost shows.

The real saver was not measured: with the displays asleep (no input for over six hours) it delivered 2 frames/s in total, so the run was discarded. Check `Get-Process LogonUI`, the machine's idle time and the delivered frame count first, as above.
