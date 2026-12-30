# Agent Mark SDK

GuideKit exposes a small, side-effect-free marking protocol for CUA, Agent Buddy and other agents. The protocol produces an overlay frame. The host agent owns screen capture, target bounds, overlay presentation and user input.

## Discovery

Run the following command to discover the protocol and supported marks.

```powershell
guidekit capabilities
```

The same data is available from Rust with `guidekit::agent_capabilities_json()`.

Every mark kind, field, range and default is defined once in `guidekit::MARKS`. `guidekit schema` prints the JSON Schema of a complete request, and `guidekit tools` prints model-ready tool definitions. See [Agent tools](AGENT_TOOLS.md).

**Agent Mark semantics.** Inspect `entrypoints.mark` and `generation.applies_to`. At current 5, showing 5 is stale, while clearing 4 removes the marks and reserves 6. The original nested `render` API and ordered `stream` messages have [different replay rules](README.md#choose-a-rendering-contract).

## Agent command

Send one UTF-8 JSON object to `guidekit mark` on stdin. The command writes one JSON frame to stdout and never clicks, types, captures a screen, speaks, or contacts a service.

`show` replaces the complete current overlay frame. Include all the marks to keep visible. The host stores the latest applied generation for each (guide, step, surface) session and passes it as `current_generation`. A show requires `generation > current_generation`. Older and equal ordinary shows yield an empty `stale` response. A missing current generation starts a fresh session without replay protection. Ordinary shows at `u64::MAX` are errors. This policy is specific to `guidekit.agent-mark.v1`. The older [presentation contract](PRESENTATION.md) retains its inclusive floor.

The default `coordinate_space` is `surface`. Points and the clip already share one logical coordinate system. A nonzero clip offset is not added again. With `coordinate_space: "normalized_1000"`, GuideKit maps brush and polyline points and text positions into the clip as `clip.origin + point * clip.size / 1000`. Supply target rectangles in surface coordinates in either mode. Apply `device_pixel_ratio` once when mapping logical points to native pixels.

```json
{
  "protocol": "guidekit.agent-mark.v1",
  "operation": "show",
  "guide_id": "agent.lesson",
  "step_id": "step.annotate",
  "surface": {
    "id": "display.primary",
    "clip": {"x": 0, "y": 0, "width": 1920, "height": 1080},
    "scale": 1.0,
    "theme": "light"
  },
  "targets": {
    "save_button": {"x": 1480, "y": 80, "width": 96, "height": 40}
  },
  "marks": [
    {
      "kind": "note",
      "id": "save-note",
      "anchor": {"target_id": "save_button"},
      "heading": "Save here",
      "body": "This note is attached to the current target."
    },
    {
      "kind": "brush",
      "id": "brush-1",
      "points": [{"x": 1380, "y": 180}, {"x": 1450, "y": 220}, {"x": 1510, "y": 180}],
      "width": 6,
      "color": "accent",
      "opacity": 0.9,
      "cap": "round",
      "join": "round"
    },
    {
      "kind": "text",
      "id": "typed-note",
      "position": {"x": 1200, "y": 280},
      "text": "Click Save when ready",
      "font": "handwriting",
      "font_size": 24,
      "color": "stroke",
      "max_width": 360
    }
  ],
  "generation": 4
}
```

`text` provides typed content for the overlay. It does not type into the active application. `font: "handwriting"` selects the same handwriting font stack used by anchored notes. `brush` provides a screen-space stroke and is suitable for circles, arrows, underlines and freehand emphasis when the agent has already chosen the points.

## Computer-use marks

Three kinds describe what a computer-use agent is doing. None of them moves the real cursor or sends input.

| Kind | Location | Rendered fields |
| --- | --- | --- |
| `pointer` | exactly one of `anchor` or `position` | `position`, `state` (`hover`, `press`, `drag`), `button`, `angle`, `label`, `motion`, `settle_ms` |
| `ripple` | exactly one of `anchor` or `position` | `center`, `radius` (default 24 × scale), `duration_ms` (default 450), `animated`, `color` |
| `spotlight` | `anchor` | `hole`, `radius`, `dim` (0.05–0.9, default 0.3) |

A frame holds at most one spotlight. GuideKit always moves it to `items[0]` so the scrim sits under every other mark. A spotlight whose window lies completely outside the clip is dropped rather than darkening the whole surface.

`motion` declares how the host animates a pointer from its previous position. GuideKit never runs a clock. The kinds are `spring` (`response` seconds, `damping` fraction), `critical` (`omega`), `linear` (`speed` in logical pixels per second) and `instant`. The default spring has response 0.34 s and damping 0.74, which settles to within 0.1 % in 505 ms. `settle_ms` reports that bound when it does not depend on distance. `reduced_motion` forces `instant` and static ripples.

## Screenshot pixels and capture

Models usually answer in pixels of the screenshot they saw. With `coordinate_space: "picture_px"` and `picture: {"width": 1280, "height": 720}`, screen-scope points map as `clip.origin + point * clip.size / picture.size`. Points must lie inside the picture. Target rectangles stay in surface coordinates. The ink stream rejects `picture_px`.

`capture: "exclude"` asks the host to keep the overlay out of the agent's own screen observations, for example with `WDA_EXCLUDEFROMCAPTURE`. `"include"` lets the agent see its marks to check them. The value is echoed on the frame. When it is omitted, the host decides.

## Clear marks

Use `clear` during stop, takeover, step changes or application loss. A clear request requires an explicit reason.

```json
{
  "protocol": "guidekit.agent-mark.v1",
  "operation": "clear",
  "guide_id": "agent.lesson",
  "step_id": "step.annotate",
  "surface": {
    "id": "display.primary",
    "clip": {"x": 0, "y": 0, "width": 1920, "height": 1080},
    "scale": 1.0,
    "theme": "light"
  },
  "reason": "takeover",
  "generation": 5
}
```

Valid reasons are `stop`, `takeover` and `step_change`. A valid clear is authoritative for its own session, even if its request generation is older. It returns `cleared`, preserves the reason, removes all items, and reserves one generation above the larger of the requested and current generations, saturating at `u64::MAX`. For example, clearing 4 with current 5 reserves 6. Show 6 is stale, and show 7 can draw. At exhaustion, open a new session. Because a delayed clear takes priority, do not reuse a session for an unrelated guide. Match responses to the active session and recheck against the latest applied generation before presenting asynchronous output.

## Host integration

CUA and Agent Buddy adapters can use the same sequence.

1. Read target bounds from the current screen observation or application adapter.
2. Call `guidekit mark` with `operation` set to `"show"` and the complete frame.
3. Render `items` in an always-on-top overlay clipped to `clip`.
4. Preserve `input_passthrough: true` so the overlay never consumes user input.
5. Send `clear` before takeover, stop, step changes or a failed target observation.
6. Drop `status: "stale"` frames and keep the latest successful generation.

The overlay host must clip the actual pixels of text, notes, stroke widths, arrowheads and ellipses. GuideKit does not know the final text layout, so text clipping remains a host responsibility.

## Local playback on Windows

The [native example](examples/windows-overlay/README.md) consumes a fresh show request. Use `GuideKitOverlay.exe --request FILE` for static marks or `GuideKitOverlay.exe --draw FILE --speed 1.25` for progressive, opaque, round brushes with one visible segment each. Replay invokes `guidekit mark` again. The Windows host interpolates the returned complete point arrays on its own clock.

## Live ink

Use [the incremental stream](STREAM.md) for a pen whose future points are not yet known. Rust `InkStream`, `guidekit stream` and the native Windows `--stream` host use the separate `guidekit.ink.v1` protocol. Each message has a strict sequence number. A stream clear can jump ahead but never reuse an old number. `write` commits a single handwriting-font run. `panel` shows grouped lettering together. `reply` types system-font text progressively on a dark plate. `resize` changes the selected plate and its text together. These operations never synthesize typing into a target window.

## Rust API

Rust adapters can call `guidekit::render_agent_mark_json(&str)` and discover capabilities with `guidekit::agent_capabilities_json()`. The existing `render_presentation_json` API remains available for callers that already use the nested presentation contract.
