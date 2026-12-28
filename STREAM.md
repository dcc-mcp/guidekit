# Native ink stream

Each UTF-8 JSON line is a new event, with a flushed response in input order. A connection owns one surface, one pen and at most one selected board. Keep stdin open while the overlay is needed. The full-frame [mark API](AGENT_MARKING.md) remains available for mixed target annotations.

Use `entrypoints.stream` in `guidekit capabilities`. Both repeated and older sequence numbers are rejected, including a repeated clear. This connection uses no frame generation. [Compare the three entry points](README.md#choose-a-rendering-contract).

| Path | Responsibility |
| --- | --- |
| Rust `guidekit::InkStream::default()` | Use `apply(InkEvent)` for a typed delta, or `process_json(&str)` for a JSON response. No screen or input side effects. |
| `guidekit stream` | A persistent, headless NDJSON processor. Replies with `status: "ok"` plus the event, normalized geometry where applicable, and cubic segments. |
| `GuideKitOverlay.exe --stream --seconds 600` | Windows renderer. Redirect stdin and stdout. It starts **one** sibling Rust process, validates the order, and responds with `status: "applied"` after applying each update. Normal EOF disposes the windows. |
| `examples/macos-overlay/main.swift` | Experimental AppKit/Core Graphics sink for Rust output. Supports basic drawing, paint and handwriting. It uses queued display invalidation. It does not implement the Windows guided lesson or selection controls. Build and runtime verification on macOS are outstanding. |

## Pen example

Send each event when the next samples are available. The second and third lines can be arbitrarily far apart within the lifetime of the host.

```jsonl
{"seq":1,"op":"open","protocol":"guidekit.ink.v1","surface":{"id":"primary","clip":{"x":0,"y":0,"width":850,"height":540},"scale":1,"theme":"light"}}
{"seq":2,"op":"begin","id":"a","color":"#147EEC","width":4,"points":[{"x":30,"y":50}]}
{"seq":3,"op":"append","id":"a","points":[{"x":90,"y":80},{"x":120,"y":40}]}
{"seq":4,"op":"end","id":"a"}
{"seq":5,"op":"begin","id":"b","color":"#163A61","width":5,"points":[{"x":50,"y":40}]}
{"seq":6,"op":"append","id":"b","points":[{"x":85,"y":90}]}
{"seq":7,"op":"cancel","id":"b"}
{"seq":8,"op":"write","position":{"x":35,"y":120},"text":"选择 Windows 版本","font_size":32,"color":"#163A61"}
{"seq":9,"op":"paint","strokes":[{"from":{"x":35,"y":175},"to":{"x":255,"y":171},"width":3,"color":"#147EEC"}]}
{"seq":10,"op":"clear"}
```

- Start at sequence 1 and increment by one, up to 2⁵³−1. Only a clear can jump over a missing sequence. Duplicate and invalid events have no effect and return `status: "error"` with `last_seq`. Correct the event before reusing its rejected sequence. If an invalid packet was pipelined, check every acknowledgement. A clear with a fresh higher sequence invalidates delayed messages.
- Limit each record to 65,536 bytes, excluding the line ending. Use 1–256 **new** points per begin or append, including the first point of a stroke. Total stroke length can exceed one packet. A stroke uses an opaque `#RRGGBB` pen with round ends, width above zero and at most 256 DIPs. Multiple contiguous appends may share a native batch and post-batch state. The host returns one acknowledgement per event. Do not sum the cumulative point counts.
- The Rust processor keeps two distinct points, maps new samples to surface units and emits cubic Bézier segments. Width, positions and motion of previously committed strokes do not depend on the next packet. An end commits the affected area. A cancel restores it byte-for-byte from the committed backing store. A clear also removes committed content and the active group.
- `paint` commits 1–128 independent opaque sweeps. Equal endpoints give a round dab. The Windows brush study uses only these marks and ordinary pen events. Only the sender decodes the reference image. A handwriting `write` commits one single-line run at a time. No character stroke order is inferred.
- For `coordinate_space: "surface"`, points are display-local DIPs, including the clip origin. The optional `normalized_1000` space maps XY into the clip. Board offsets, font sizes and widths stay in DIPs. Each new point must be within the logical clip. The native renderer uses the current monitor's measured DPI once and clips rasterized pixels to the DIB. The local example is scoped to one monitor.
- Read replies concurrently with writing, or use a bounded number of in-flight messages. A stopped reader eventually applies backpressure. `completed_ms` uses the host's monotonic clock. `work_ms` covers applying a native batch. Neither field means the monitor has displayed the change. The first `reply` acknowledgement covers the board and the start of the text animation.

## Selections and typed replies

After opening the surface above, send a panel using an anchor in surface space. Its pivot is fractional within the board. Each line position is local to the original unscaled top-left.

```jsonl
{"seq":2,"op":"panel","factor":1,"board":{"id":"intro","anchor":{"x":400,"y":230},"pivot":{"x":0.5,"y":0.5},"width":368,"height":140,"radius":20,"background":"#FFF9E8","border":"#147EEC","lines":[{"position":{"x":24,"y":20},"text":"DCC Buddy","font_size":32,"color":"#163A61"},{"position":{"x":24,"y":78},"text":"选择 Windows 版","font_size":26,"color":"#096C7C"}]}}
{"seq":3,"op":"resize","id":"intro","factor":1.25}
{"seq":4,"op":"resize","id":"intro","factor":1}
{"seq":5,"op":"clear"}
{"seq":6,"op":"reply","id":"step","anchor":{"x":400,"y":230},"pivot":{"x":0.5,"y":0.5},"width":368,"lines":["选择 Windows 版","找到 x64-setup.exe"],"font_size":26,"factor":1,"interval_ms":55}
{"seq":7,"op":"resize","id":"step","factor":0.75}
{"seq":8,"op":"clear"}
```

`panel` uses handwriting faces. `reply` draws a dark rounded plate and progressively reveals system-font text using .NET text elements. It accepts 1–6 caller-wrapped lines with a 12–96 DIP font and a 12–500 ms interval. `panel` accepts 1–16 runs with 6–144 DIP fonts. Each line has a 512-byte limit. The renderer does not infer newlines or automatically fit all scripts. Inspect the returned `lettering` bounds, actual font names and clipping flag.

For an already presented reply, set `instant: true` to display all text on the first update. The lesson uses this when returning to the same step, disclosure state and style, including after an interrupted reveal. A step change or explicit style selection starts a new animation.

Resize is absolute from 0.25× to 4×, subject to the surface bounds. The panel expands around its original pivot. Width, height, radius, stroke and text geometry scale together. The renderer rebuilds glyph paths from a fixed em and restores uncovered pixels. Pen marks outside the selection do not move. Finish or cancel any active stroke before selecting. While selected, only resize and clear are accepted. The old text and board are retained vector instructions, never sampled from another app.

## Windows acceptance

For a fully non-presenting rebuild and provider-fault tests, use [the isolated suite](examples/windows-overlay/HEADLESS_CHECKS.md). The commands below include visible demonstrations.

Build with [the offline Windows example](examples/windows-overlay/README.md). From the repository root with an existing Python 3.12 interpreter, run these checks separately.

```powershell
py -3.12 examples/windows-overlay/verify_guide.py
py -3.12 examples/windows-overlay/verify_stream.py
py -3.12 examples/windows-overlay/verify_batches.py
py -3.12 examples/windows-overlay/live_demo.py --paper --sketch --pause 2 --hold 60
```

The first check uses the real Rust stream and offscreen GDI+ geometry. The others briefly open native windows. The optional white paper is a separate process that never receives the stroke stream. The demo waits for its owner to close. Use the control strip or let it time out.

The local desktop lesson uses `desktop_guide.py --window HWND --seconds 600 --style t` with an explicitly selected Chrome handle. Choose `h` for handwriting. It matches the exact pages and resource version in `desktop-routes.json`, uses `guidekit evaluate` for fact-based step selection, and draws with the streaming host. It does not navigate, download, install or click. Raw mouse notification registration is limited to the active, visible, window-bound lesson. Only wheel indicators are used. Accessibility change notifications are limited to the selected process and window. Switching off target hides the marks, but the separate exit control stays available. The observation and rendering loops cannot guarantee zero visible stale frames.

The optional `ReferenceStudy.exe FILE X Y WIDTH SECONDS MINIMUM_BATCH_MS --gouache --paper` sender estimates local colours and gradients using the installed Windows image decoder and emits visible brush layers. X, Y and WIDTH are primary-monitor DIPs. The caller supplies a local reference. No reference artwork is bundled. The shared `ink-theme.json` specifies font preferences, ink colours, brush variation and timing. The reference study keeps colours sampled from its source. No ink-wash mode is implemented.
