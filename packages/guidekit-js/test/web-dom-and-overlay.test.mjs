import test from "node:test";
import assert from "node:assert/strict";
import {
  expandBounds,
  mergeLineRects,
  resolveLassoPolygonForElement,
  layoutMarginNotes,
  circledBadge,
  resolveColor,
} from "../index.mjs";

test("mergeLineRects coalesces same-line text fragments and splits multi-line spans cleanly", () => {
  const merged = mergeLineRects([
    { left: 100, top: 200, width: 120, height: 22 },
    { left: 220, top: 201, width: 95, height: 21 },
    { left: 100, top: 232, width: 180, height: 22 },
    { left: 0, top: 0, width: 0, height: 22 }, // empty whitespace skipped
  ]);
  assert.equal(merged.length, 2);
  assert.deepEqual(merged[0], { x: 100, y: 200, width: 215, height: 22 });
  assert.deepEqual(merged[1], { x: 100, y: 232, width: 180, height: 22 });
});

test("resolveLassoPolygonForElement strictly encloses the recognized DOM element with zero inward slicing", () => {
  const elRect = { x: 920, y: 140, width: 320, height: 410 };
  const pad = 8;
  const poly = resolveLassoPolygonForElement(elRect, { padding: pad, chamfer: 10 });
  assert.ok(poly.length >= 12);

  // Every vertex must lie on or outside the expanded bounding envelope (never slicing into the element!)
  const minX = Math.min(...poly.map((p) => p.x));
  const maxX = Math.max(...poly.map((p) => p.x));
  const minY = Math.min(...poly.map((p) => p.y));
  const maxY = Math.max(...poly.map((p) => p.y));
  assert.equal(minX, elRect.x - pad);
  assert.equal(maxX, elRect.x + elRect.width + pad);
  assert.equal(minY, elRect.y - pad);
  assert.equal(maxY, elRect.y + elRect.height + pad);

  // No vertex may fall strictly inside the inner element rect
  for (const pt of poly) {
    const insideX = pt.x > elRect.x && pt.x < elRect.x + elRect.width;
    const insideY = pt.y > elRect.y && pt.y < elRect.y + elRect.height;
    assert.equal(insideX && insideY, false, `vertex (${pt.x},${pt.y}) sliced into inner element`);
  }
});

test("layoutMarginNotes prevents overlap and keeps notes inside viewport", () => {
  const placed = layoutMarginNotes(
    [
      { id: "n1", desiredY: 160, height: 68 },
      { id: "n2", desiredY: 185, height: 76 },
      { id: "n3", desiredY: 880, height: 72 },
    ],
    { marginX: 980, marginWidth: 320, viewportHeight: 920, minGap: 18 }
  );
  assert.equal(placed.length, 3);
  assert.ok(placed[1].y >= placed[0].y + placed[0].height + 18, "notes n1 and n2 must not overlap");
  assert.ok(placed[2].y + placed[2].height <= 920 - 16, "bottom note must stay inside viewport");
});

test("expandBounds clamps cleanly and semantic colors + circled badges resolve", () => {
  const b = expandBounds({ x: 4, y: 6, width: 100, height: 50 }, 10, { x: 0, y: 0, width: 1280, height: 720 });
  assert.deepEqual(b, { x: 0, y: 0, width: 114, height: 66 });
  assert.equal(circledBadge(10), "⑩");
  assert.equal(circledBadge(13), "⑬");
  assert.equal(resolveColor("orange"), "#EA8C35");
});
