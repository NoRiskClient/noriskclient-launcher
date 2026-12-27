import { test } from "node:test";
import assert from "node:assert/strict";
import {
  afterFrame,
  beforeFrame,
  formatTime,
  frameRate,
  overlaySpan,
  snapOffset,
  stepFrame,
  tidy,
  timeView,
} from "../../src/components/clips/editor/shared.ts";

const FPS = 60;
const frame = (seconds: number) => Math.floor(seconds * FPS + 0.01);

test("one step shows exactly the next or the previous frame", () => {
  const view = timeView([], 10);
  let at = 0;
  for (let index = 1; index <= 120; index++) {
    at = stepFrame(view, at, FPS, 1);
    assert.equal(frame(at), index);
  }
  for (let index = 119; index >= 0; index--) {
    at = stepFrame(view, at, FPS, -1);
    assert.equal(frame(at), index);
  }
  assert.equal(frame(stepFrame(view, at, FPS, -1)), 0);
});

test("a step jumps over a stretch that was cut out", () => {
  const view = timeView([{ startSeconds: 2, endSeconds: 4 }], 10);
  const last = stepFrame(view, 4, FPS, -1);
  assert.equal(frame(last), 119);
  assert.equal(frame(stepFrame(view, last, FPS, 1)), 240);
});

test("a step into a cut that runs to the end stays where it is", () => {
  const view = timeView([{ startSeconds: 8, endSeconds: 10 }], 10);
  const last = 479.5 / FPS;
  assert.equal(stepFrame(view, last, FPS, 1), last);
});

test("start and end keep the frame on screen and drop its neighbours", () => {
  for (const index of [1, 2, 7, 59, 61, 333]) {
    const shown = (index + 0.5) / FPS;
    const start = tidy(beforeFrame(shown, FPS));
    const end = tidy(afterFrame(shown, FPS));
    assert.ok(start <= index / FPS && start > (index - 1) / FPS, `start for frame ${index}`);
    assert.ok(end > index / FPS && end <= (index + 1) / FPS, `end for frame ${index}`);
  }
  assert.equal(beforeFrame(0, FPS), 0);
});

test("an unknown frame rate falls back to thirty", () => {
  assert.equal(frameRate(0), 30);
  assert.equal(frameRate(null), 30);
  assert.equal(frameRate(144), 144);
});

test("a new overlay starts at the playhead and runs for three seconds", () => {
  const view = timeView([], 20);
  assert.deepEqual(overlaySpan(view, 5, 0, 20), { startSeconds: 5, endSeconds: 8 });
  assert.deepEqual(overlaySpan(view, 19, 0, 20), { startSeconds: 17, endSeconds: 20 });
  assert.deepEqual(overlaySpan(view, 1, 4, 6), { startSeconds: 4, endSeconds: 6 });
});

test("a new overlay counts its three seconds without the parts cut out", () => {
  const view = timeView([{ startSeconds: 6, endSeconds: 10 }], 20);
  assert.deepEqual(overlaySpan(view, 5, 0, 20), { startSeconds: 5, endSeconds: 12 });
});

test("an edge snaps to the nearest target in reach and to nothing beyond it", () => {
  assert.equal(snapOffset([5], [4.9, 5.05], 0.2).toFixed(3), "0.050");
  assert.equal(snapOffset([5], [6], 0.2), 0);
  assert.equal(snapOffset([1, 3], [3.1], 0.2).toFixed(3), "0.100");
  assert.equal(snapOffset([5], [], 0.2), 0);
});

test("the clock does not lose a tenth to rounding", () => {
  assert.equal(formatTime(0.3), "0:00.3");
  assert.equal(formatTime(65.7), "1:05.7");
  assert.equal(formatTime(1.29, 2), "0:01.29");
  assert.equal(formatTime(59.999), "0:59.9");
});
