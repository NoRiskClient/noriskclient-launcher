import { test } from "node:test";
import assert from "node:assert/strict";
import { timeView } from "../../src/components/clips/editor/shared.ts";
import { freeStretch, movedStretch } from "../../src/components/clips/editor/stretches.ts";
import { WHOLE_PICTURE, zoomAt, zoomTarget, zoomTransform } from "../../src/components/clips/editor/zooms.ts";

const zoom = { startSeconds: 2, endSeconds: 6, factor: 2, focusX: 1, focusY: 0 };
const span = (startSeconds: number, endSeconds: number) => ({ startSeconds, endSeconds });

test("a zoom eases in and out exactly like the saved clip", () => {
  const size = (at: number) => zoomAt([zoom], at).size;
  assert.equal(size(1.9), 1);
  assert.equal(size(2), 1);
  assert.ok(Math.abs(size(2.15) - 1 / 1.5) < 1e-9);
  assert.equal(size(4), 0.5);
  assert.ok(Math.abs(size(5.85) - 1 / 1.5) < 1e-6);
  assert.deepEqual(zoomAt([zoom], 6), WHOLE_PICTURE);
});

test("the shown part stays inside the picture at every step", () => {
  for (let at = 2; at < 6; at += 0.01) {
    const { left, top, size } = zoomAt([{ ...zoom, factor: 4 }], at);
    assert.ok(left >= 0 && left + size <= 1 + 1e-9 && top >= 0 && top + size <= 1 + 1e-9);
  }
  assert.deepEqual(zoomTarget(zoom), { left: 0.5, top: 0, size: 0.5 });
});

test("the preview only moves the picture while a zoom is on", () => {
  assert.equal(zoomTransform(WHOLE_PICTURE), "");
  assert.equal(zoomTransform({ left: 0.5, top: 0.25, size: 0.5 }), "scale(2) translate(-50%, -25%)");
});

test("a new stretch starts at the playhead and takes what is free there", () => {
  const view = timeView([], 20);
  assert.deepEqual(freeStretch([], view, 5, 0, 20), span(5, 8));
  assert.deepEqual(freeStretch([span(6, 9)], view, 5, 0, 20), span(3, 6));
  assert.equal(freeStretch([span(4, 9)], view, 5, 0, 20), null);
  assert.equal(freeStretch([span(0, 5), span(5.3, 9)], view, 5.1, 0, 20), null);
});

test("stretches push against each other instead of overlapping", () => {
  const view = timeView([], 20);
  const spans = [span(1, 3), span(5, 8), span(10, 12)];
  assert.deepEqual(movedStretch(spans, 1, spans[1], "move", 9, view), span(7, 10));
  assert.deepEqual(movedStretch(spans, 1, spans[1], "move", -9, view), span(3, 6));
  assert.deepEqual(movedStretch(spans, 1, spans[1], "start", -9, view), span(3, 8));
  assert.deepEqual(movedStretch(spans, 1, spans[1], "end", 9, view), span(5, 10));
  assert.deepEqual(movedStretch(spans, 1, spans[1], "end", -9, view), span(5, 5.5));
  assert.deepEqual(movedStretch(spans, 1, spans[1], "move", 0.4, view, () => 0.1), span(5.5, 8.5));
});

test("a stretch moved across a cut keeps the length that is seen", () => {
  const view = timeView([span(6, 8)], 20);
  const moved = movedStretch([span(2, 5)], 0, span(2, 5), "move", 2, view);
  assert.deepEqual(moved, span(4, 9));
});
