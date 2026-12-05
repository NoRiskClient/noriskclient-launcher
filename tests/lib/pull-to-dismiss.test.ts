import { test } from "node:test";
import assert from "node:assert/strict";
import { dismissLook, shouldDismiss } from "../../src/lib/pull-to-dismiss.ts";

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
