import test from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import {
  ALL_MARQUEE_HANDLES,
  GuideKitSession,
  Marks,
  criticallyDampedEase,
  hitTestSelectionHandle,
  selectionHandleRects,
} from "../index.mjs";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, "..", "..", "..");

function findGuidekitBin() {
  const exe = process.platform === "win32" ? "guidekit.exe" : "guidekit";
  for (const profile of ["release", "debug"]) {
    const p = path.join(repoRoot, "target", profile, exe);
    if (existsSync(p)) return p;
  }
  return null;
}

test("8-point selection handles and adaptive edge hit-testing match Rust core", () => {
  const b = { x: 100, y: 80, width: 240, height: 120 };
  const rects = selectionHandleRects(b, 1.0);
  assert.equal(rects.length, ALL_MARQUEE_HANDLES.length);
  for (const r of rects) {
    assert.equal(
      hitTestSelectionHandle({ x: r.x + r.width / 2, y: r.y + r.height / 2 }, b, 1.0),
      r.handle
    );
  }
  assert.equal(hitTestSelectionHandle({ x: 150, y: 81 }, b, 1.0), "top");
  assert.equal(hitTestSelectionHandle({ x: 220, y: 140 }, b, 1.0), null);
});

test("criticallyDampedEase is bounded and monotonic", () => {
  assert.equal(criticallyDampedEase(0), 0);
  assert.equal(criticallyDampedEase(1), 1);
  assert.ok(criticallyDampedEase(0.3) < criticallyDampedEase(0.6));
  assert.ok(criticallyDampedEase(0.5) > 0.7);
});

test("GuideKitSession builds valid requests accepted by guidekit CLI", () => {
  const session = new GuideKitSession({
    guideId: "js-demo",
    surface: {
      id: "main",
      clip: { x: 0, y: 0, width: 1280, height: 720 },
      scale: 1.0,
      theme: "dark",
      ink_style: "hand",
    },
  }).setTarget("save_btn", { x: 80, y: 40, width: 140, height: 40 });

  const req = session.buildShow([
    Marks.circle("c1", "save_btn", { padding: 6 }),
    Marks.chiselHighlighter("hi", [{ x: 80, y: 60 }, { x: 240, y: 60 }]),
    Marks.feltPen("pen", [{ x: 300, y: 160 }, { x: 460, y: 200 }]),
    Marks.marqueeRect("sel", { x: 520, y: 100, width: 320, height: 220 }, { label: "JS SDK", dim_outside: 0.2 }),
  ]);

  const bin = findGuidekitBin();
  if (bin) {
    const raw = execFileSync(bin, ["mark"], { input: JSON.stringify(req), encoding: "utf8" });
    const frame = JSON.parse(raw);
    assert.equal(frame.status, "rendered");
    assert.equal(frame.items.length, 4);
    assert.equal(frame.items[1].nib, "chisel_highlighter");
    assert.equal(frame.items[3].kind, "marquee");
  }

  const patchReq = session.buildPatch({
    upsert: [Marks.marqueeLasso("lasso", [{ x: 10, y: 10 }, { x: 100, y: 20 }, { x: 80, y: 90 }])],
    remove: ["c1"],
  });
  assert.equal(patchReq.generation, 2);
  assert.equal(patchReq.marks.length, 4);

  const clearReq = session.buildClear("stop");
  assert.equal(clearReq.operation, "clear");
  assert.equal(clearReq.reason, "stop");

  const bindMsg = session.buildBindPid(4242, { hideWhenUnfocused: true });
  assert.equal(bindMsg.op, "bind_target");
  assert.equal(bindMsg.pid, 4242);
  assert.equal(bindMsg.options.follow_move, true);
  assert.equal(bindMsg.options.follow_visibility, true);
  assert.equal(bindMsg.options.hide_when_unfocused, true);
  assert.deepEqual(session.buildUnbindTarget(), { op: "unbind_target" });
});
