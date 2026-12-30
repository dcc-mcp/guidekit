# GuideKit Multi-Product SDK Integration

## 1. Pure-Rust Core + Raster (`guidekit`)

Embed `guidekit` directly when you render pixels in-process (e.g., StageCut video frames or screenshot annotators):

```rust
let raw = guidekit::render_agent_mark_json(&req_json)?;
let frame: guidekit::RenderFrame = serde_json::from_str(&raw)?;
let mut buf = guidekit::RasterBuffer::new(width, height, guidekit::PixelFormat::Rgba8Premul);
guidekit::render_frame_at(&frame, elapsed_s, dpr, &mut buf);
buf.composite_onto_unpremul_rgba(dst_rgba_pixels, width, height);
```

## 2. Sync Rust IPC Client (`guidekit-client`, backed by `ipckit`)

Uses `ipckit::LocalSocketStream` / `ipckit::LocalSocketListener` (zero Tokio runtime) so `guidekit-client`, `guidekit-overlay`, `dcc-buddy`, `dcc-cua`, and `dcc-skydive` share one cross-platform IPC transport:

```rust
use guidekit_client::{GuideKitClient, SceneBuilder, surface};
use guidekit::presentation::{Bounds, Theme};

let mut client = GuideKitClient::connect("dcc-cua", surface("main", 1920.0, 1080.0, Theme::Dark, true));
// Onboarding mode: track live app PID (follow move/resize, auto-hide on minimize/cloak, natural Z-order)
client.bind_pid(target_pid)?;
let marks = SceneBuilder::new()
    .marquee_rect("roi", Bounds { x: 400.0, y: 200.0, width: 640.0, height: 360.0 }, Some("ROI".into()), 0.22)
    .build();
let _ = client.show(marks, guidekit::CoordinateSpace::Surface, None, None)?;
let (lease, _) = client.yield_overlay(500, Some("cua-screenshot".into()))?;
// ... capture clean frame ...
let _ = client.restore_overlay(lease)?;
```

Connect to the shared `dcc-buddy` daemon with `GuideKitClient::dcc_buddy(...)`.

## 3. C / C++ / C# FFI (`guidekit-ffi`)

Include `crates/guidekit-ffi/include/guidekit.h` and link `guidekit_ffi`:
- `guidekit_mark(req_json)` → compiled `RenderFrame` JSON (free with `guidekit_free_string`).
- `guidekit_render_frame_rgba(frame_json, w, h, elapsed_s, dpr, bgra, out_buf, out_len)` → renders straight into an engine texture upload buffer.
- `guidekit_build_bind_target_json(pid, hwnd, follow_move, follow_resize, follow_visibility, follow_z_order, hide_when_unfocused, auto_clear_on_exit)` / `guidekit_build_unbind_target_json()` → build PID-tracking IPC envelopes.

## 4. Python DCC SDK (`python/guidekit`)

Pure Python stdlib (no `pip` binary wheels required inside Maya/Blender/Houdini):
```python
import os
from guidekit import GuideKitClient, Surface, callout, note, reply
client = GuideKitClient.connect("blender-onboarding", Surface.dark(1920, 1080, hand_ink=True))
client.bind_pid(os.getpid(), follow_z_order=True, hide_when_unfocused=False)
with client.yielded(ttl_ms=400):
    pass
```

## 5. Real Web / Browser / WebView / StageCut (`packages/guidekit-js`, `@guidekit/sdk`)

Zero-dependency ESM SDK with Retina/HiDPI Canvas2D + native browser typography overlay and exact DOM recognition (also bundled inside StageCut via `stagecut guidekit web-sdk --out <dir>`):

```js
import {
  GuideKitWebOverlay,
  resolveDomTargets,
  resolveTextRangeRects,
  resolveLassoPolygonForElement,
  layoutMarginNotes,
} from "@guidekit/sdk";

const overlay = new GuideKitWebOverlay(document.body);
const { targets } = resolveDomTargets(document, {
  panel: { selector: ".pinned-item-list-item", padding: 6 },
});
const lines = resolveTextRangeRects(
  document.querySelector("article.markdown-body p"),
  "The production harness for creative software"
);
const lassoPoly = resolveLassoPolygonForElement(targets.panel, { padding: 7, chamfer: 14 });
const notes = layoutMarginNotes(
  [{ desiredY: targets.panel.y, height: 84, heading: "中文重点翻译", body: "..." }],
  { marginX: 1138, marginWidth: 460, viewportHeight: window.innerHeight }
);
overlay.setScene({
  scale: 1.0,
  items: [
    { kind: "underline", id: "u1", line_rects: lines, color: "#EA8C35" },
    { kind: "marquee", id: "m1", bounds: targets.panel, points: lassoPoly, color: "#2563EB" },
    ...notes.map((n, i) => ({ kind: "note", id: `n${i}`, appearance: "margin", badge_number: i + 1, ...n })),
  ],
});
```

For headless 2K real-webpage demo video recording with StageCut (`2480×1360` → `2560×1440` 1:1 Studio Backdrop + automatic `--focus-track`), run:

```bash
stagecut guidekit web-sdk --out ./guidekit-web --json
node ./guidekit-web/web_annotate.mjs web-plan.json -o raw_2k.mp4 --focus-track focus.json --screenplay screenplay.json --json
stagecut auto-camera screenplay.json --focus-track focus.json --spotlight -o directed.json --json
stagecut render directed.json -o final_2k.mp4 --json
```
