# GuideKit Mark Catalog (`guidekit.agent-mark.v1`)

All 22 mark kinds are derived from a single source of truth in `src/catalog.rs`. Inspect live schemas via `guidekit schema` or `guidekit tools`.

| Kind | Scope | Primary Use | Hand Ink / Raster Feature |
| --- | --- | --- | --- |
| `circle` | Target | Circle one control or draw 3D ground orbit | `perspective_tilt` (0..0.8) 3D foreshortening + shadow, or overshooting hand ellipse |
| `arrow` | Target | Connect `from` → `to` | Solid notched dart (`clean`) or bold open-V barbs (`hand`), plus 3D soaring `elevation` + shadow |
| `underline` | Target | Underline a label or webpage sentence | Optional `color`, delicate tapered hand-ink sweep |
| `note` | Target | Floating card OR borderless webpage reading margin note | `appearance: "card" \| "margin"`, `badge_number` (`①..⑳`), matching `color` |
| `freehand` | Target | Target-relative stroke | Follows control bounds |
| `polyline` | Screen | Plain screen path | Optional `style: "hand"` |
| `brush` | Screen | Styled or physical nib stroke | `nib`: `felt_pen`, `chisel_highlighter` (30°), `marker` (Copic 3.2:1 bristle channels), `eraser` (visible animated head), `vector` |
| `text` | Screen | Screen label / Chinese & Latin handwriting | `align` (`left`/`center`/`right`), CJK handwriting (`YouYuan`/`Segoe Print`), 11 Skydive `text_style` levels |
| `gesture` | Target | Inert drag preview | Upward curved dashed arc + gliding frosted drag puck |
| `pointer` | TargetOrScreen | Presented agent cursor | Logarithmic travel + trail + velocity smear |
| `ripple` | TargetOrScreen | Click confirmation | Spring-pop double ring + radial burst rays |
| `spotlight` | Target | Focus hole (max 1/frame) | Band-free smoothstep feathered vignette |
| `rect` | TargetOrScreen | Rounded glass/outline box (flowchart cards) | Translucent/pastel fill + two hand-drawn L-strokes when `style: "hand"` |
| `line` | Screen | Straight / dashed guide | Redline end-cap ticks + optional hand ink |
| `arc` | TargetOrScreen | Radial gauge / ring | Ambient bloom + glowing tip dot or hand ink |
| `platter` | TargetOrScreen | Frosted glass info card | `PlatterPlacement` avoids `surface.obstacles`, optional `dismissible` close chip |
| `marquee` | TargetOrScreen | Rectangular / lasso selection | Diagonal drag-sweep, two-pass `[4,4]` marching ants, 8 handles, `W×H` pill |
| `whiteboard` | TargetOrScreen | Pull-out sketch canvas | Dot-grid/grid/lined paper, chrome header, isolated erasable ink layer, `dismissible` close chip |
| `reply` | TargetOrScreen | Progressive on-screen agent reply | Smooth character typewriter reveal, status dot, obstacle avoidance |
| `callout` | TargetOrScreen | Numbered step badge (`1..99`) | Unified frosted glass pill + curved Bézier leader + double-halo pin |
| `box3d` | TargetOrScreen | Perspective 3D spatial bounding cage | Grounded shadow, lit top/side volume faces, dashed hidden back edges, RGB `X/Y/Z` axes, tag |
| `status_pill` | TargetOrScreen | Skydive task / pause / Guardian capsule | `working` (3.6s shimmer), `pause_confirm` (countdown bar), `notice` (Guardian alert) + `dismissible` close chip |

## Generation & Safety Rules

- `show` requires `generation > current_generation`; equal/older frames return `status: "stale"`.
- `clear` requires `reason` (`stop`, `takeover`, `step_change`) and always succeeds with `next = saturating_add(max(generation, current_generation), 1)`.
- `u64::MAX` is reserved for emergency cleanup.
- Hard limits: `max_marks = 128`, `max_points_per_stroke = 256`, `max_input_bytes = 1 MiB`, `max_obstacles = 64`.
- Supported `surface.scale`: `1.0`, `1.5`, `2.0`; `device_pixel_ratio`: `0.25..=8.0`.
