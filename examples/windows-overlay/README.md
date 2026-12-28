# Local Windows overlay

For verification without visible windows, use [Rebuild and isolated Windows verification](HEADLESS_CHECKS.md). The normal visual commands below are separate.

This example takes a [GuideKit show request](../../AGENT_MARKING.md), calls the sibling `guidekit.exe mark` over stdin and stdout, and draws in a transparent topmost Win32 window. A separate control strip accepts clicks. The ink uses layered, transparent, tool and no-activate styles. The example has no browser dependency, agent connection, screen recorder or input injector.

## Run from the repository root

Use Windows x64 with per-monitor DPI v2 support, the .NET Framework 4.8 compiler, Rust and locally cached dependencies. Close any previous demo before rebuilding. The build uses offline Cargo and the installed compiler.

```powershell
.\examples\windows-overlay\build.ps1
.\target\debug\GuideKitOverlay.exe --verify | Out-Null
.\target\debug\GuideKitOverlay.exe --sketch --speed 1 --seconds 600
```

Place a light background under the drawing to see the black strokes clearly. The example paints only ink. **重播** invokes the CLI again with a newer generation. **暂停** and **继续** freeze and resume the stroke clock. The **1×** button cycles through 1.25×, 1.5×, 2×, 0.75× and 1×. Changing speed starts a fresh replay if a drawing is present. **看标记** switches to the static request. **清除** cancels pending ticks and removes the ink window before issuing a clear and a deliberately late show. **退出** closes both windows. Timeout is measured from launch, including pauses. The default is 600 seconds and the maximum is 1800.

## Other requests

Run one command at a time. The first example draws a wave, a returning stroke and a single dot using normalized points with a fractional clip origin. The second shows text, handwriting, a translucent marker and a target note.

```powershell
.\target\debug\GuideKitOverlay.exe --draw .\examples\windows-overlay\curve-test.json --speed 1.25 --seconds 120
.\target\debug\GuideKitOverlay.exe --request .\examples\windows-overlay\ink-demo.json --seconds 120
```

- Supply a UTF-8 `guidekit.agent-mark.v1` show request up to 1 MiB with a positive generation. The host reads the file once per session, supplies `current_generation` and replaces the device pixel ratio with the selected monitor DPI divided by 96. Restart the host to load edits to the file.
- Use `--screens` to log monitor order. `--monitor N` chooses one zero-based display. The default is the primary display. Display-local logical coordinates use DIPs. The host adds the physical monitor origin after scaling. The clip must fit that display and the bitmap may contain up to 16,777,216 pixels. Only the built-in `--sketch` fits a 2048 × 880 drawing to the work area with room for controls. A change in monitor bounds or DPI closes the example.
- `--draw` takes ordered opaque, round-cap, round-join brushes, each with one visible segment. It rejects unsupported output. Use `--request` for mixed or translucent marks. Progressive drawing smooths and tapers lines. Static brush rendering can differ. Neither mode tracks moving UI targets.
- `--speed` accepts 0.25 through 3. Playback consumes a complete CLI frame. Each stroke is flattened into a polyline and timed by distance, with a short pen lift. This is a host presentation feature. For actual incremental input, use the separate [`--stream` mode](../../STREAM.md).
- Normal runs require capture affinity 0. The separate static `--exclude-test` lasts at most 60 seconds. It checks affinity 17 on the ink window, restores the old value before destruction and leaves the toolbar visible. Capture behavior can depend on the capturing application.

## Measurements and checks

- `--verify-batches` runs the C# dispatcher tests without displaying a window. They use the production reader and fixed input schedules, including arrivals during the refresh wait and a final pending event at EOF. Each group is capped at 32 consecutive appends and 1024 points. Barriers and over-budget appends belong to the next group.
- `verify_batches.py` uses the actual native process and piped bursts, validating per-event receipts and state transitions. `verify_stream.py` tests rollback, a clear during drawing and the pixel backing under a resized panel. `verify_guide.py` exercises 400 native offscreen layout cases, bounded motion and target recovery.

The example writes JSON lines to `target\debug\overlay-<pid>.jsonl`. To read one run from PowerShell, launch it with `Start-Process` and keep the returned process object.

```powershell
$p = Start-Process -FilePath (Resolve-Path .\target\debug\GuideKitOverlay.exe).Path -ArgumentList '--sketch --seconds 60' -PassThru
Get-Content "target\debug\overlay-$($p.Id).jsonl" -Wait
```

- `--verify` tests monotone interpolation, a simulated scheduling delay, offscreen rasterization at 96/120/144/192 DPI, and real primary-display show, clear, late-frame rejection, foreground preservation and disposal. It briefly shows native ink. Check exit code 0 and the final `verified` record.
- `--probe X Y` tests a known painted physical desktop pixel with `WindowFromPoint`. Supply once for a static frame or repeat for multiple points at the end of progressive drawing. A transparent point or a recipient in the host process fails the check. The log also reports the ink buffer color and horizontal and vertical red deficits over white, integrated across 33 pixels. This diagnostic neither captures the desktop nor sends a click.
- `mark.cli_ms` measures process startup through response validation. `timing.seconds` covers active drawing including lifts, excluding CLI setup and pauses. `interval_ms` measures successive completed layer updates during the same stroke. `between_strokes_ms` includes pen lifts. `step_units` reports arc length advanced between updates in source units. `draw_ms` and `submit_ms` separate rasterization from the Windows call. These measurements do not count physical monitor refreshes.
- A worker waits on DWM with a sleep fallback and coalesces UI work. The renderer reuses one premultiplied DIB and updates the dirty rectangle near the tip. A failed indirect update switches to full submission. Delays longer than 1/30 second extend stroke duration to limit sudden jumps. The log reports this extension in `stall_extension_ms`. A slow or virtual desktop can take longer to finish.
- For a fair before/after run, keep the same input path, display, DPI, work area and speed. Compare completed runs and distinguish the initial CLI delay from the drawing clock. The user's Skydive screenshot supports shape and color comparison only.
