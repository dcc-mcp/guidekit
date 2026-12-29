# Presentation Contract v1

A separate, versioned presentation contract keyed by `guide_id` and `step_id`. It leaves the v1 evaluator (`CONTRACT.md`, `guidekit::evaluate_json`, `guidekit evaluate`) completely unchanged.

Use `guidekit::render_presentation_json(request: &str) -> Result<String, String>` or pipe one UTF-8 JSON object to `guidekit render` on stdin (1 MiB maximum).

**Legacy semantics.** This nested contract allows an equal ordinary generation. At current 5, rendering 5 is valid, cancelling 4 returns stale, and cancelling 5 clears to 6. Inspect `entrypoints.render` in `guidekit capabilities`. Its top-level generation rules belong to [Agent Mark](AGENT_MARKING.md). [Compare all entry points](README.md#choose-a-rendering-contract).

## Supported Marks

- `circle` — anchored sketch circle around a target control with optional `padding`.
- `arrow` — anchored directional arrow between `from` and `to` anchors.
- `underline` — anchored underline below a target control with optional `offset_y`.
- `note` — anchored short note with an optional short `heading` (handwriting stack with glyph fallback) and explanatory `body` (system font stack).
- `freehand` — anchored freehand polyline points relative to the target origin.
- `polyline` — screen-space freehand points in surface coordinates. The renderer clips visible segments to `surface.clip` and keeps the frame input-transparent.
- `brush` — screen-space freehand points with optional `width`, `color`, `opacity`, `cap` and `join`. Colors accept theme tokens such as `stroke` and `accent`, or 6/8-digit hex values.
- `text` — typed screen text at a surface point. Set `font` to `handwriting` for a handwritten note, or leave it as `system` for ordinary screen text. `font_size`, `color` and `max_width` are optional.
- `gesture` — inert drag preview between `from` and `to` anchors with `duration_ms` and normalized `progress` (`0.0..=1.0`). Produces a ghost pointer position when `reduced_motion` is `false`, or a static path with no ghost pointer when `reduced_motion` is `true`.

## Host Guarantees

- Hosts supply current `targets` bounds and authorized `surface.clip`. Moving or resizing a target updates rendered coordinates. Missing anchors are omitted and listed in `hidden_anchors`.
- Surface points and `surface.clip` share the same logical origin. A clip at (100, 40) leaves (0, 0) outside. A point at (110, 50) is already inside. Do not add the clip origin again. Only normalized points in the agent and stream protocols use `clip.origin + point * clip.size / 1000`. Target-relative freehand points remain relative to the target. Apply `surface.device_pixel_ratio` once when rendering logical points to physical pixels.
- All rendered frames set `input_passthrough: true`. Hosts must clip all actual drawn pixels—including `note` text/background, full stroke widths, arrowheads, and `circle` ellipses—to `frame.clip`.
- For this original nested `render` protocol, `current_generation` is an inclusive floor. Generations below it return an empty `stale` frame, including delayed cancellations. An equal ordinary generation may replace the frame. An equal or newer cancellation (`stop`, `takeover`, `step_change`) clears all marks before geometry validation and increments the request generation with saturation. Ordinary rendering at `u64::MAX` fails. This preserves the original v1 contract. Use [agent mark](AGENT_MARKING.md) for strictly increasing shows and authoritative scoped clears. The [live stream](STREAM.md) has its own per-connection sequence numbers.
- Supported scale factors are `1.0` (100%), `1.5` (150%), and `2.0` (200%).
- Themes are `light` and `dark` with product-neutral fallback tokens. Product adapters may supply an optional versioned `surface.profile` (`version: 1`) containing plain font family lists (`heading_font`, `body_font`) and `#RRGGBB`/`#RRGGBBAA` hex overrides (`stroke`, `accent`, `note_bg`, `note_fg`, `ghost_pointer`); arbitrary CSS is rejected. See `examples/dcc-buddy/profile.json` for a consumer-boundary profile aligned with `artwork.lock`.
- Speech and input execution remain outside the renderer.

## Shared Fixture

`fixtures/presentation-drag-preview.json` is shared across desktop and DCC adapters. It circles a control, adds a short note, and previews a drag gesture with a ghost pointer without sending real pointer movement, clicks, keystrokes, or step advancement.
