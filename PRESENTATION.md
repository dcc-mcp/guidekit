# Presentation Contract v1

A separate, versioned presentation contract keyed by `guide_id` and `step_id`. It leaves the v1 evaluator (`CONTRACT.md`, `guidekit::evaluate_json`, `guidekit evaluate`) completely unchanged.

Use `guidekit::render_presentation_json(request: &str) -> Result<String, String>` or pipe one UTF-8 JSON object to `guidekit render` on stdin (1 MiB maximum).

## Supported Marks

- `circle` — anchored sketch circle around a target control with optional `padding`.
- `arrow` — anchored directional arrow between `from` and `to` anchors.
- `underline` — anchored underline below a target control with optional `offset_y`.
- `note` — anchored short note with an optional short `heading` (handwriting stack with glyph fallback) and explanatory `body` (system font stack).
- `freehand` — anchored freehand polyline points relative to the target origin.
- `gesture` — inert drag preview between `from` and `to` anchors with `duration_ms` and normalized `progress` (`0.0..=1.0`). Produces a ghost pointer position when `reduced_motion` is `false`, or a static path with no ghost pointer when `reduced_motion` is `true`.

## Host Guarantees

- Hosts supply current `targets` bounds and authorized `surface.clip`. Moving or resizing a target updates rendered coordinates. Missing anchors are omitted and listed in `hidden_anchors`.
- All rendered frames set `input_passthrough: true`. Hosts must clip all actual drawn pixels—including `note` text/background, full stroke widths, arrowheads, and `circle` ellipses—to `frame.clip`.
- Hosts supply a monotonic `generation`, optional `current_generation`, and optional `cancel_reason` (`stop`, `takeover`, `step_change`). Cancellation clears all marks and advances `generation` before full mark/target geometry validation. `u64::MAX` is reserved from ordinary rendering for generation exhaustion (ordinary render requests with `generation == u64::MAX` fail with an error), while cancellation at `u64::MAX` still returns a cleared frame at `u64::MAX` so cleanup is guaranteed without allowing subsequent ordinary frames to restore cleared marks. Late frames with `generation < current_generation` return `status: "stale"` with empty `items` so they cannot restore obsolete marks.
- Supported scale factors are `1.0` (100%), `1.5` (150%), and `2.0` (200%).
- Themes are `light` and `dark`, aligned with pinned `artwork.lock` design tokens.
- Speech and input execution remain outside the renderer.

## Shared Fixture

`fixtures/presentation-drag-preview.json` is shared across desktop and DCC adapters. It circles a control, adds a short note, and previews a drag gesture with a ghost pointer without sending real pointer movement, clicks, keystrokes, or step advancement.
