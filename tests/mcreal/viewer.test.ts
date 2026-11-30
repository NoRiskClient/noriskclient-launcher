import { test } from "node:test";
import assert from "node:assert/strict";
import { clampPan, dismissLook, pinchScale, settleScale, shouldDismiss } from "../../src/lib/mcreal-viewer.ts";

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

test("pulling the picture down fades the background more the further it goes", () => {
  const start = dismissLook(0, 800);
  const halfway = dismissLook(200, 800);
  assert.equal(start.backdrop, 1);
  assert.ok(halfway.backdrop < 1 && halfway.backdrop > dismissLook(400, 800).backdrop);
  assert.ok(halfway.scale < 1);
});

test("pulling the picture up does not close it", () => {
  assert.equal(dismissLook(-200, 800).backdrop, 1);
  assert.equal(shouldDismiss(-300, -2, 800), false);
});

test("a long pull or a quick flick down closes the picture", () => {
  assert.equal(shouldDismiss(200, 0, 800), true);
  assert.equal(shouldDismiss(40, 0.9, 800), true);
});

test("a short slow pull lets the picture spring back", () => {
  assert.equal(shouldDismiss(60, 0.1, 800), false);
});

test("letting go of a picture that is barely zoomed returns it to its full size", () => {
  assert.equal(settleScale(1.12), 1);
});

test("letting go of a clearly zoomed picture keeps the zoom", () => {
  assert.equal(settleScale(1.6), 1.6);
});
