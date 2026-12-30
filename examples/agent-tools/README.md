# Agent tools preview (1:1 Skydive showcase)

A reference host for [`guidekit call`](../../AGENT_TOOLS.md). `build.mjs` runs six scripted model tool calls (`guidekit_mark_show` and incremental `guidekit_mark_patch`) through the real CLI and writes `frames.js`. `preview.html` plays the returned frames over a mock creative application and shows each tool call next to the GuideKit report and live physics parameters.

```powershell
cargo build --locked --bin guidekit
node examples/agent-tools/build.mjs
start examples/agent-tools/preview.html
```

The script demonstrates:
1. Logarithmic Skydive pointer flight (`600 * ln(1 + d/100) / ln(7)`, critically damped $\omega = 7$) with tapered trail, velocity smear and glass `rect` highlight.
2. Press scale (`0.91`), 400 ms `TapBurst` ripple and animated `arc` progress ring.
3. Incremental `guidekit_mark_patch` adding a `physical_nib` `brush` stroke (rendering Rust `RasterInkPen` `dabs[]` with speed/pressure thinning and seeded lift-off taper), a dashed `line` and `text_style: "callout"` label.
4. A frosted glass `platter` in `picture_px` coordinates that automatically springs clear of the registered bottom Composer bar via `PlatterPlacement` (`12 px` gap + half-cycle `spring_pop` entrance), paired with a `spotlight`.
5. Stale `frame_id` refusal leaving the active overlay untouched.
6. Incremental `guidekit_mark_patch` removing the spotlight/platter, keeping the arc, and reporting a missing target honestly.

Open `preview.html?manual` and call `window.__advance(ms)` to step the timeline frame by frame for StageCut recordings.

The preview is a visual reference, not a native overlay. It does not exclude itself from capture or pass input through.
