# Linux canvas overlay

`canvas_host.py` is a Linux host for the complete frames emitted by
`guidekit canvas`. It creates one retained, input-transparent ARGB window per
screen key, shows the current screen, and keeps earlier screen windows alive
until EOF. The host renders strokes, marker opacity, labels, pointers and
per-item transparent erasure masks with the display system's Cairo Xlib
backend.

Run the Rust canvas process and put the host after it in the NDJSON pipe.

```sh
cargo build --offline --locked
guidekit canvas < examples/canvas/probe.ndjson \
  | python3 examples/linux-overlay/canvas_host.py
```

The host requires `DISPLAY` and an X11 or XWayland socket. WSLg provides both
`DISPLAY=:0` and `WAYLAND_DISPLAY=wayland-0`, so this host uses XWayland while
the compositor remains the real WSLg display. A native Wayland backend is not
implemented because the frozen project has no Wayland or GUI dependency.

The window has an empty XFixes input region and every incoming frame must keep
`input_passthrough=true`. The host therefore never receives pointer or keyboard
input. `--window-id-file` writes the native X11 ids for an independent display
capture check.

For protocol-only tests on a machine without a display, use `--dry-run`. That
path validates full frames and retains one frame per screen, but it is not an
external visibility test.
