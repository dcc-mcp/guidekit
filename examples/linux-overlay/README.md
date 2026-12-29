# Linux canvas overlay host

`canvas_host.py` is a platform-native X11/XWayland consumer for complete
`guidekit.canvas.v1` frames. This submission carries the Linux host, strict
frame validation, a local protocol fixture and offline tests. It does not add
the Rust Canvas producer or a new shared Canvas core.

## Offline checks

Run these commands from the repository root with the existing Python runtime.
They do not open a display.

```sh
python3 -B -X utf8 -m unittest discover -s tests/linux -v
python3 -B examples/linux-overlay/canvas_host.py --dry-run \
  < tests/linux/fixtures/canvas_frames.ndjson
```

The fixture exercises two screen keys, a switch back to the first screen,
strokes, ASCII labels and pointers with empty mask arrays. The tests also cover strict
UTF-8 input, duplicate JSON keys, unpaired surrogates, non-finite numbers,
screen-map validation, X11 INT16 origins, CARD16 dimensions and retained-frame
state. Protocol output is written as UTF-8 bytes independently of the process
locale.

## Display path

The graphical path requires `DISPLAY`, an X11 or XWayland socket, a 32-bit ARGB
visual and XFixes. The host creates one input-transparent ARGB window per
screen key and uses Cairo's Xlib backend. Native Wayland rendering is not
implemented. Real compositing, click-through, monitor placement, DPI behavior
and frame-rate behavior require a separate Linux display run and are outside
this offline submission.

Feed a producer that emits complete `guidekit.canvas.v1` frames into the host.
The current `main` branch does not contain that Rust Canvas producer, so this
scope must remain paired with the shared Canvas integration tracked in
[issue #4](https://github.com/DCC-MCP/GuideKit/issues/4).

## Screen mapping

Without `--screen-map`, each screen key uses the X11 root origin `(0, 0)` and
the host retains one window per key. With `--screen-map PATH`, pass a UTF-8 JSON
object such as the following.

```json
{"0":{"x":0,"y":0},"1":{"x":1920,"y":0}}
```

The map must cover every incoming screen key. Origins are signed INT16 root
coordinates from `-32768` through `32767`. Window dimensions are unsigned
CARD16 values from `1` through `65535`, with the stricter surface limits
documented by the host. Incoming frame width and height values must be integer
pixels before a native window is created. RandR discovery and per-monitor DPI
conversion are not provided.

`--dry-run` validates and retains frames without opening a display.
