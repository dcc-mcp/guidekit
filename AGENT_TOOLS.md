# Agent tools

GuideKit publishes one mark catalog. The same table drives the request parser limits, `guidekit capabilities`, a JSON Schema for `guidekit mark`, and MCP-compatible tool definitions. A desktop companion such as DCC Skydive, a CUA adapter or a Sky-style assistant can register the tools with a model without copying a schema by hand.

## Split intent from host state

A model authors intent only: which marks to draw, where, and why. The host supplies everything it observes or must keep consistent.

| Owner | Fields |
| --- | --- |
| Model (tool `arguments`) | `marks` (or `upsert`/`remove` for patch), `coordinate_space`, optional estimated `targets`, `frame_id` of the observation it used |
| Host (`context`) | `guide_id`, `step_id`, `surface` (including optional reserved `obstacles`), `generation`, `current_generation`, optional `current_marks`, observed `targets`, `reduced_motion`, `picture`, `capture`, latest `frame_id`, `supported_kinds` |

Host targets override model targets with the same id. The model never sees or reasons about generations, clip rectangles or device pixel ratios.

## Discovery

```powershell
guidekit tools        # MCP tools/list shape: name, title, description, inputSchema, annotations
guidekit schema       # JSON Schema 2020-12 for a complete guidekit mark request
guidekit capabilities # protocol semantics, catalog summary and every limit
```

Rust callers use `guidekit::agent_tools_json()`, `guidekit::agent_mark_request_schema()` and `guidekit::MARKS`. Each `MarkSpec` carries `kind`, `scope`, `summary`, `use_when`, typed `fields` and a valid `example`.

Three tools are published.

| Tool | Purpose | Maps to |
| --- | --- | --- |
| `guidekit_mark_show` | Replace the whole annotation frame | `mark` with `operation: show` |
| `guidekit_mark_patch` | Incrementally `upsert` marks by stable id and/or `remove` ids against `context.current_marks` (Skydive `DrawingScene` semantics) | `mark` with `operation: show` |
| `guidekit_mark_clear` | Remove every mark with `stop`, `takeover` or `step_change` | `mark` with `operation: clear` |

All three are inert. Their annotations declare `readOnlyHint: true` and `destructiveHint: false`. The overlay changes what the user sees, never application state.

## Motion physics, glass marks & layout

`guidekit::physics` exposes pure, deterministic, clock-free evaluators for responsive desktop overlay motion and layout:

- **Analytic 2D spring (`Spring2D`, `SpringParams`)**: default `response = 0.34 s`, `damping = 0.74` ($\alpha = 13.675$, $\omega_d = 12.430$, 505 ms settle) with exact analytical velocity derivatives for $C^1$ retargeting mid-flight.
- **Logarithmic pointer timing & 4-mode flight**: $d_{\text{eff}} = 600 \cdot \ln(1 + d/100) / \ln 7$ at `balanced` (5200 pt/s), `deliberate` (2600 pt/s) or `fast` (instant), eased by normalized critically-damped $\omega = 7$, plus `SkydiveCursorMotion` (tapered 1 ms trail, velocity smear up to 13%, 22 ms / 105 ms press scale 0.91, 400 ms `TapBurst`) and half-cycle `spring_pop` (`0.72 -> 1.0`).
- **Physical `RasterInkPen` & `InkMotion`**: speed-driven virtual pressure, dynamic nib width/flow, deterministic splitmix64 value noise (`ink_noise`), seeded lift-off taper, clamped cubic Hermite subdivision ($\le 3$ px), and 35 ms exponential pacing (`InkPacer`). Available on `brush` marks (`width_model: "physical_nib"`) and `guidekit.ink.v1` `begin`/`append` deltas.
- **Hand-drawn pressure ink (`guidekit::ink`) & pure-Rust rasterizer (`guidekit::raster`)**: set `style: "hand"` on a `circle`, `arrow`, `underline`, `rect`, `line`, `arc`, `polyline`, `freehand`, `callout`, or `box3d` mark, or `surface.ink_style: "hand"` for the whole frame. `brush` supports `nib: "felt_pen" | "chisel_highlighter" | "marker" | "eraser" | "vector"` — `felt_pen` uses Beer-Lambert wet-ink absorption with dry paper-tooth grain, `marker` uses an oriented `3.2:1` Copic broad nib with per-fiber alpha ceilings so overlapping dabs keep crisp bristle channels, `chisel_highlighter` uses a `30°` slanted 4×4 MSAA convex-hull coverage mask with fibers & dwell so overlapping passes never double-darken, and `eraser` sweeps a visible moving rubber eraser head without punching through whiteboard paper. `IncrementalSceneInk` advances only `(prev_t, now_t]` per frame with tiny dirty rectangles for 60 fps GPU overlays.
- **3D spatial depth, Skydive status pills & webpage reading margin notes (`box3d`, `status_pill`, `note`, `underline`, `whiteboard`, `reply`, `callout`)**: draw perspective `box3d` cages (lit top/side volume faces, dashed hidden back edges, grounded shadow, RGB `X/Y/Z` axes), `perspective_tilt` 3D ground orbit `circle`s, soaring `elevation` solid notched or hand `arrow`s with ground shadows, `status_pill` capsules (`working` 3.6 s shimmer, `pause_confirm` countdown, `notice` Guardian alert with `dismissible` close chip), borderless webpage reading `note` (`appearance: "margin"`, `badge_number: 1..=99`) paired with color-coded tapered `underline`s, pull-out `whiteboard` canvases, progressive `reply` cards, and unified glass `callout` pills.
- **Rectangular & lasso marquee selection (`kind: "marquee"`)**: accepts exactly one of `anchor`, `bounds`, or `points` (lasso polygon), renders a critically-damped diagonal drag-sweep reveal, optional `dim_outside` scrim, Skydive two-pass white-under-black `[4,4]` animated marching ants, 8 square resize handles with adaptive edge hit-testing (`selection_handle_rects` / `hit_test_selection_handle`), and a live `W×H` / `label` pill.
- **Glass marks & `PlatterPlacement`**: `rect`, `line`, `arc`, and frosted `platter` marks, 11 semantic `TextStyle` levels (`large_title` 26/32 through `caption2` 10/13), 24 Skydive Light/Dark semantic colors, and automatic obstacle avoidance against `surface.obstacles` (pushing `platter` and `reply` cards clear of composer bars/taskbars with a 12 px scaled gap and 2D minimum-distance fallback). `CallReport.layout_metrics` returns the exact scaled padding and obstacle gap to the model.

## Calling a tool

Send one `guidekit.tool-call.v1` envelope to `guidekit call` on stdin.

```json
{
  "protocol": "guidekit.tool-call.v1",
  "tool": "guidekit_mark_show",
  "arguments": {
    "coordinate_space": "normalized_1000",
    "marks": [
      {"kind": "circle", "id": "ring", "anchor": {"target_id": "save_button"}, "padding": 4},
      {"kind": "note", "id": "tip", "anchor": {"target_id": "export_button"}, "body": "Export here."},
      {"kind": "brush", "id": "ink", "points": [{"x": 100, "y": 100}, {"x": 500, "y": 400}]}
    ]
  },
  "context": {
    "guide_id": "agent.session",
    "step_id": "step.1",
    "surface": {"id": "display.primary", "clip": {"x": 0, "y": 0, "width": 1920, "height": 1080}, "scale": 1.0, "theme": "dark"},
    "generation": 8,
    "current_generation": 7,
    "targets": {"save_button": {"x": 1480, "y": 80, "width": 96, "height": 40}}
  }
}
```

The response contains the ordinary `guidekit.agent-mark.v1` frame and a report the model can read back.

```json
{
  "protocol": "guidekit.tool-call.v1",
  "tool": "guidekit_mark_show",
  "is_error": false,
  "frame": {"protocol": "guidekit.agent-mark.v1", "operation": "show", "status": "rendered", "generation": 8, "items": ["..."]},
  "report": {
    "requested": 3,
    "visible": 2,
    "marks": [
      {"id": "ring", "kind": "circle", "outcome": "visible"},
      {"id": "tip", "kind": "note", "outcome": "hidden", "missing_targets": ["export_button"]},
      {"id": "ink", "kind": "brush", "outcome": "visible"}
    ],
    "summary": "2 of 3 marks visible. note tip hidden: missing target export_button."
  }
}
```

Outcomes are `visible`, `hidden` (a referenced target is missing) and `clipped_out` (every target exists but the geometry lies outside the clip). A stale show returns the stale frame without a report.

## Freshness and host support

Marks placed on an old screenshot land on moved UI. When both the arguments and the context carry `frame_id` and they differ, the call returns `is_error: true` with `stale observation` and asks the model to observe again. A matching call echoes `report.frame_id`.

Set `context.supported_kinds` to the kinds your renderer draws. A call that uses another kind returns a tool error that lists the supported kinds, so the model can fall back, for example from `pointer` to `circle`.

Set `context.picture` to the screenshot size to let the model answer in `picture_px`. `context.capture` is forwarded to the frame.

## Errors

Envelope problems are host bugs. A wrong `protocol`, an unknown tool or a malformed `context` exits with status 2 and a message on stderr. Problems in model `arguments` return `is_error: true` with a message such as `invalid brush width: ink` or `unknown field colour`. Relay that result to the model as an MCP tool error so it can correct the call.

## Host loop

1. Observe the screen and resolve target bounds.
2. Pass the model's tool call and the current `context` to `guidekit call`.
3. Present `frame` exactly as for `guidekit mark`: drop stale frames and keep the latest applied generation.
4. Return `report` (or `error`) to the model as the tool result.
5. Call `guidekit_mark_clear` yourself before the agent acts, when the user takes over, or when the step changes.

The catalog does not add rendering obligations. Hosts that already render `guidekit mark` frames render tool-call frames unchanged.

The [agent tools preview](examples/agent-tools/README.md) is a small reference host that plays real `guidekit call` results, including pointer motion, ripples, a spotlight, a refused stale observation and a hidden-target report.
