# Wet Ink, Chisel Highlighter, Marquee & StageCut Integration

## 1. Brush Nibs (`brush.nib`)

- **`felt_pen`** (default): Beer-Lambert wet-ink absorption (`T = exp(-(1 + 0.1*n0) * flow * conc)`). Pressure swells smoothly on bends (`r0 = 60 * scale`) and tapers cleanly at entry (`0.16..1.0`) and lift-off (`0.04..1.0`). Use with `width_model: "physical_nib"`.
- **`chisel_highlighter`**: 4×4 subpixel MSAA rotated chisel nib convex hull backed by a 16-bit per-pixel coverage mask. Overlapping passes over the exact same text or control **never double-darken**. Pair with `opacity: 0.40..0.48` and `color: "yellow"` or `"cyan"`.
- **`marker`**: High-flow wide nib with deeper pigment saturation.
- **`vector`**: Crisp uniform stroke that opts out of `surface.ink_style: "hand"`.

## 2. Rectangular & Lasso Marquee (`kind: "marquee"`)

Provide **exactly one** geometry source:
- `anchor`: track a named target (plus optional `padding`).
- `bounds`: `{x, y, width, height}` screen rectangle.
- `points`: polygon vertices (3+ points render as a closed lasso).

Key visual fields:
- `marching_ants: true` — two-pass white-under-black `[4, 4]` animated dashed outline (high contrast on both dark and light UIs).
- `handles: true` — 8 square resize handles (4 corners + 4 midpoints) with adaptive edge hit-testing.
- `drag_sweep: true` — critically damped (`omega = 7`) diagonal drag-sweep reveal.
- `dim_outside: 0.0..=0.9` — optional scrim outside the selection box.
- `size_badge: true` + optional `label` — floating live `W×H` dimension pill.
- `action`: `"select" | "copy" | "cut" | "paste" | "move" | "resize"`.

## 3. Embedding in StageCut Screenplays & Screenshots

StageCut natively embeds the pure-Rust `guidekit` raster engine:

- **Video screenplay (`edit.guidekit`)**:
  ```json
  {
    "start_ms": 1200,
    "end_ms": 4800,
    "ink_style": "hand",
    "theme": "dark",
    "animate_pen": true,
    "marks": [
      {"kind": "marquee", "id": "roi", "bounds": {"x": 380, "y": 140, "width": 520, "height": 300}, "dim_outside": 0.22, "label": "SHADER GRAPH"},
      {"kind": "brush", "id": "hi", "points": [{"x": 120, "y": 90}, {"x": 340, "y": 90}], "width": 22, "color": "yellow", "opacity": 0.44, "nib": "chisel_highlighter"}
    ]
  }
  ```
- **Annotated screenshots (`stagecut annotate`)**: add `"marks": [...]` and optional `"ink_style": "hand"` to `annotations.json`.
- **Catalog inspection**: run `stagecut guidekit capabilities` / `stagecut guidekit schema` / `stagecut guidekit tools`.
