import { test } from "node:test";
import assert from "node:assert/strict";
import { DEFAULT_FRAMING, guideFor, movedFocus } from "../../src/components/clips/editor/framing.ts";

const vertical = { ...DEFAULT_FRAMING, shape: "vertical" as const };

test("the frame sits in the middle until it is moved", () => {
  const guide = guideFor(vertical, 16 / 9)!;
  assert.equal(guide.height, 1);
  assert.ok(Math.abs(guide.width - 81 / 256) < 1e-9);
  assert.ok(Math.abs(guide.left + guide.width / 2 - 0.5) < 1e-9);
});

test("the original shape has no frame", () => {
  assert.equal(guideFor(DEFAULT_FRAMING, 16 / 9), null);
});

test("dragging moves the frame with the pointer and stops at the edges", () => {
  const guide = guideFor(vertical, 16 / 9)!;
  const moved = { ...vertical, ...movedFocus(vertical, guide, 0.1, 0.4) };
  assert.ok(Math.abs(guideFor(moved, 16 / 9)!.left - guide.left - 0.1) < 1e-3);
  assert.equal(moved.focusY, 0.5);
  assert.equal(movedFocus(vertical, guide, 5, 0).focusX, 1);
  assert.equal(movedFocus(vertical, guide, -5, 0).focusX, 0);
});

test("a tall clip moves its frame up and down", () => {
  const square = { ...DEFAULT_FRAMING, shape: "square" as const };
  const guide = guideFor(square, 9 / 16)!;
  assert.equal(guide.width, 1);
  assert.equal(movedFocus(square, guide, 0.3, -5).focusY, 0);
  assert.equal(movedFocus(square, guide, 0.3, -5).focusX, 0.5);
});
