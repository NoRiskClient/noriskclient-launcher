import assert from "node:assert/strict";
import { test } from "node:test";

import { createFrameGate } from "../../src/lib/frame-gate.ts";

const framesPerSecond = (displayHz: number, fps: number) => {
  const isDue = createFrameGate(fps);
  let drawn = 0;
  for (let frame = 1; frame <= displayHz * 10; frame++) {
    if (isDue((frame * 1000) / displayHz)) drawn++;
  }
  return drawn / 10;
};

for (const displayHz of [60, 75, 120, 144, 240]) {
  test(`draws 30 frames a second on a ${displayHz} Hz display`, () => {
    assert.ok(Math.abs(framesPerSecond(displayHz, 30) - 30) < 0.5);
  });
}

test("does not catch up after a pause", () => {
  const isDue = createFrameGate(30);
  isDue(0);
  assert.equal(isDue(10_000), true);
  assert.equal(isDue(10_007), false);
});
