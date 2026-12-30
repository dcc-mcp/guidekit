// Generate 1:1 Skydive-grade preview frames by running real `guidekit call` tool calls
// (both `guidekit_mark_show` and incremental `guidekit_mark_patch`).
// Usage: node examples/agent-tools/build.mjs [path/to/guidekit(.exe)]
import { execFileSync } from "node:child_process";
import { existsSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, "..", "..");
const exe = process.argv[2]
  ?? [join(root, "target", "debug", "guidekit.exe"), join(root, "target", "debug", "guidekit")].find(existsSync);
if (!exe) throw new Error("build guidekit first: cargo build --locked --bin guidekit");

// Host-owned surface with a bottom Skydive-style composer bar registered in `obstacles`.
const obstacles = [{ x: 340, y: 634, width: 600, height: 68 }];
const surface = {
  id: "display.primary",
  clip: { x: 0, y: 0, width: 1280, height: 720 },
  scale: 1.0,
  theme: "dark",
  obstacles,
};

// Observed by the host from the mock DCC / creative application, in surface coordinates.
const targets = {
  export_menu: { x: 24, y: 14, width: 84, height: 28 },
  format_png: { x: 470, y: 300, width: 150, height: 40 },
  viewport_art: { x: 40, y: 96, width: 360, height: 460 },
  export_button: { x: 1060, y: 636, width: 176, height: 48 },
};
const picture = { width: 640, height: 360 };

// Scripted model turn sequence exercising all 1:1 Skydive primitives.
const steps = [
  {
    tool: "guidekit_mark_show",
    caption: "Logarithmic Skydive cursor flight + glass rect on File",
    hold: 2300,
    args: {
      marks: [
        { kind: "rect", id: "menu-box", anchor: { target_id: "export_menu" }, padding: 4, radius: 8, fill: "primary_fill", stroke: "link" },
        { kind: "pointer", id: "agent", anchor: { target_id: "export_menu" }, treatment: "skydive", speed_preset: "balanced", trail: true, smear: true, label: "Inspecting File" },
      ],
    },
  },
  {
    tool: "guidekit_mark_show",
    caption: "Critically-damped flight, press scale 0.91, TapBurst & progress arc",
    hold: 2600,
    args: {
      marks: [
        { kind: "rect", id: "png-box", anchor: { target_id: "format_png" }, padding: 6, radius: 10, fill: "secondary_fill", stroke: "green" },
        { kind: "arc", id: "png-arc", anchor: { target_id: "format_png" }, radius: 34, start_degrees: -90, end_degrees: 165, width: 3.5, color: "green" },
        { kind: "ripple", id: "tap", anchor: { target_id: "format_png" }, duration_ms: 400, color: "link" },
        { kind: "pointer", id: "agent", anchor: { target_id: "format_png" }, state: "press", button: "left", treatment: "skydive", speed_preset: "balanced", trail: true, smear: true, label: "Select PNG" },
      ],
    },
  },
  {
    tool: "guidekit_mark_patch",
    caption: "Scene patch: physical RasterInkPen nib + lift-off taper & semantic typography",
    hold: 3000,
    args: {
      remove: ["tap"],
      upsert: [
        {
          kind: "brush",
          id: "nib-ring",
          points: [
            { x: 112, y: 158 }, { x: 220, y: 134 }, { x: 332, y: 166 },
            { x: 368, y: 274 }, { x: 348, y: 408 }, { x: 238, y: 468 },
            { x: 118, y: 444 }, { x: 76, y: 326 }, { x: 104, y: 196 },
          ],
          width: 11,
          color: "orange",
          width_model: "physical_nib",
          seed: 42,
          speed: 1150,
        },
        { kind: "line", id: "guide-line", from: { x: 374, y: 318 }, to: { x: 464, y: 318 }, color: "cyan", dashed: true },
        { kind: "text", id: "art-label", position: { x: 86, y: 486 }, text: "Physical nib: speed/pressure + lift-off taper", text_style: "callout", emphasized: true, color: "primary" },
      ],
    },
  },
  {
    tool: "guidekit_mark_show",
    caption: "Frosted platter springs clear of bottom Composer obstacle + spotlight",
    hold: 3400,
    args: {
      coordinate_space: "picture_px",
      marks: [
        { kind: "spotlight", id: "focus", anchor: { target_id: "export_button" }, padding: 8, radius: 12, dim: 0.32 },
        { kind: "arc", id: "export-arc", anchor: { target_id: "export_button" }, radius: 42, start_degrees: -90, end_degrees: 210, width: 3.5, color: "link" },
        {
          kind: "platter",
          id: "composer-safe",
          // Desired position overlaps the bottom Composer obstacle (y=634..702);
          // GuideKit's PlatterPlacement shifts it cleanly above the bar.
          position: { x: 230, y: 306 },
          width: 310,
          height: 82,
          heading: "PlatterPlacement active",
          body: "Desired y=612 overlapped the Composer bar; shifted clear with 12 px gap.",
          text_style: "callout",
          radius: 14,
        },
        { kind: "pointer", id: "agent", position: { x: 574, y: 330 }, treatment: "skydive", speed_preset: "deliberate", trail: true, smear: true, label: "Export PNG" },
      ],
    },
  },
  {
    tool: "guidekit_mark_show",
    caption: "Stale observation frame_id is refused; live overlay stays intact",
    hold: 2600,
    frameId: "f5",
    args: {
      frame_id: "f4",
      marks: [{ kind: "pointer", id: "agent", anchor: { target_id: "export_menu" } }],
    },
  },
  {
    tool: "guidekit_mark_patch",
    caption: "Incremental patch removes spotlight, keeps arc & reports missing target",
    hold: 3200,
    args: {
      remove: ["focus", "composer-safe"],
      upsert: [
        { kind: "pointer", id: "agent", anchor: { target_id: "export_button" }, state: "press", button: "left", motion: { kind: "critical", omega: 9 }, label: "Done" },
        { kind: "ripple", id: "confirm-tap", anchor: { target_id: "export_button" }, duration_ms: 400, color: "green" },
        { kind: "platter", id: "missing-platter", anchor: { target_id: "share_button" }, body: "Share link." },
      ],
    },
  },
];

let currentGen = null;
let currentMarks = [];
let generation = 1;
const frames = [];

for (const step of steps) {
  const context = {
    guide_id: "skydive.export",
    step_id: "step.1",
    surface,
    generation,
    targets,
    picture,
    capture: "exclude",
    frame_id: step.frameId ?? `f${generation}`,
  };
  if (currentGen !== null) context.current_generation = currentGen;
  if (step.tool === "guidekit_mark_patch") context.current_marks = currentMarks;

  const call = { protocol: "guidekit.tool-call.v1", tool: step.tool, arguments: step.args, context };
  const out = JSON.parse(execFileSync(exe, ["call"], { input: JSON.stringify(call) }).toString());
  if (!out.is_error) {
    currentGen = out.frame.generation;
    // Track active surface-space marks for subsequent `guidekit_mark_patch` turns.
    if (step.tool === "guidekit_mark_show") {
      // Only keep surface-space marks directly when coordinate_space is surface; for picture_px,
      // store the target-anchored marks for clean patching.
      currentMarks = step.args.coordinate_space === "picture_px"
        ? step.args.marks.filter((m) => m.anchor)
        : step.args.marks.slice();
    } else if (step.tool === "guidekit_mark_patch") {
      const rem = new Set(step.args.remove ?? []);
      currentMarks = currentMarks.filter((m) => !rem.has(m.id));
      for (const up of step.args.upsert ?? []) {
        const idx = currentMarks.findIndex((m) => m.id === up.id);
        if (idx >= 0) currentMarks[idx] = up;
        else currentMarks.push(up);
      }
    }
  }
  frames.push({ tool: step.tool, caption: step.caption, hold: step.hold, call: step.args, result: out });
  generation += 1;
}

writeFileSync(
  join(here, "frames.js"),
  `window.GUIDEKIT_FRAMES = ${JSON.stringify({ surface, targets, obstacles, frames }, null, 2)};\n`,
);
console.log(`wrote ${frames.length} 1:1 Skydive showcase frames`);
