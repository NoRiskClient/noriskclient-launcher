import { test } from "node:test";
import assert from "node:assert/strict";
import { clampPan, pinchScale, settleScale } from "../../src/lib/mcreal-viewer.ts";

test("spreading two fingers zooms in by the same factor", () => {
  assert.equal(pinchScale(1, 100, 200), 2);
  assert.equal(pinchScale(2, 100, 150), 3);
});

test("zoom stays between the whole picture and four times", () => {
  assert.equal(pinchScale(1, 200, 100), 1);
  assert.equal(pinchScale(3, 100, 400), 4);
});

test("a picture that is not zoomed cannot be moved", () => {
  assert.deepEqual(clampPan({ x: 50, y: -30 }, 1, { width: 400, height: 225 }), { x: 0, y: 0 });
});

test("a zoomed picture can be moved only until its edge reaches the screen edge", () => {
  assert.deepEqual(clampPan({ x: 500, y: -500 }, 2, { width: 400, height: 225 }), { x: 200, y: -112.5 });
  assert.deepEqual(clampPan({ x: 30, y: 10 }, 2, { width: 400, height: 225 }), { x: 30, y: 10 });
});

test("letting go of a picture that is barely zoomed returns it to its full size", () => {
  assert.equal(settleScale(1.12), 1);
});

test("letting go of a clearly zoomed picture keeps the zoom", () => {
  assert.equal(settleScale(1.6), 1.6);
});
