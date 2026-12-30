---
name: guidekit-mark
description: >-
  Author, validate, and render inert, click-through screen annotations with GuideKit: 22 marks
  including Copic felt marker bristles, 30° 4x4 MSAA non-darkening chisel highlighters, two-pass
  marching-ants and 8-handle marquee/lasso selections, 3D spatial `box3d`/orbits/arrows, status
  pills, borderless webpage margin notes (`⑩ ⑪ ⑫`), and whiteboards with live rubber erasers.
  Use when an agent needs to annotate, underline, box-select (矩形框选), translate real webpages
  (GitHub/docs) with DOM recognition, or author StageCut `edit.guidekit` / `web_annotate.mjs` cues.
license: MIT
---

# GuideKit Mark — Inert Screen & Real-Web Annotation Workflow

GuideKit draws **inert, click-through** overlays (`input_passthrough: true`, never clicks or types).
Always prefer discovery (`guidekit capabilities`, `tools`, `schema` or `stagecut guidekit ...`) over guessing fields.

## Quick start

```bash
python scripts/guidekit.py capabilities
python scripts/guidekit.py tools
# Standalone Web SDK + real-webpage recorder via StageCut:
stagecut guidekit web-sdk --out ./guidekit-web --json
node ./guidekit-web/web_annotate.mjs web-plan.json -o raw_2k.mp4 --focus-track focus.json --screenplay screenplay.json --json
```

## Mark selection checklist (22 marks — see [mark-catalog.md](references/mark-catalog.md))

1. **Choose the right mark kind**:
   - Point out one control → `circle` (optional 3D `perspective_tilt`) or `callout` (numbered step pill)
   - Show direction / elevation → `arrow` (`style: "hand" | "clean"`, optional 3D `elevation`)
   - Highlight text without obscuring → `underline` (`color`) or `brush` (`nib: "chisel_highlighter"`)
   - Webpage reading / translation notes → `note` with `appearance: "margin"` + `badge_number` (`①..⑳`)
   - Rectangular or outward lasso selection (矩形框选) → `marquee` (`anchor`, `bounds`, or `points`; never slice into element interiors)
   - 3D spatial bounding volume → `box3d` (`show_axes: true`)
   - Live agent status / safety confirmation → `status_pill` (`working` / `pause_confirm` / `notice`, `dismissible: true`)
   - Scratchpad explanation & erasing → `whiteboard` + `reply` + `brush` (`nib: "felt_pen"` / `"eraser"`)
2. **Real-Web DOM recognition (never guess pixel coordinates)**:
   - Use `@guidekit/sdk` (`resolveDomTargets`, `resolveTextRangeRects`, `resolveLassoPolygonForElement`, `layoutMarginNotes`) so underlines hug `Range.getClientRects()`, marquees wrap true element borders, and right-margin Chinese notes never collide.
   - For StageCut 2K videos (`2560×1440`, `backdrop.padding: 40`), capture at `1653×907 @ 1.5×` (`2480×1360` 1:1 unscaled) and direct via `stagecut auto-camera --focus-track focus.json`.
3. **Prevent self-observation loops & always clean up**:
   - Set `"capture": "exclude"` during observation turns; `"include"` only when recording demos.
   - Issue `operation: "clear"` with `reason: "takeover"`, `"step_change"`, or `"stop"`.

## References

- Full 22-mark schema, limits, and generation rules: [references/mark-catalog.md](references/mark-catalog.md)
- Wet-ink nibs, chisel highlighter, marquee selection, and StageCut `edit.guidekit`: [references/marquee-and-ink.md](references/marquee-and-ink.md)
