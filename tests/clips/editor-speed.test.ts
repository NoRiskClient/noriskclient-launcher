import { test } from "node:test";
import assert from "node:assert/strict";
import { timeView } from "../../src/components/clips/editor/shared.ts";
import { draggedBy, rateAt, rateSteps } from "../../src/components/clips/editor/speeds.ts";

const span = (startSeconds: number, endSeconds: number) => ({ startSeconds, endSeconds });
const speed = (startSeconds: number, endSeconds: number, rate: number) => ({ startSeconds, endSeconds, rate });
const near = (a: number, b: number) => assert.ok(Math.abs(a - b) < 1e-9, `${a} is not ${b}`);

test("the timeline shows how long the saved clip takes", () => {
  const view = timeView([], 10, [speed(2, 4, 0.5), speed(6, 8, 2)]);
  assert.equal(view.length, 11);
  assert.deepEqual([0, 2, 3, 4, 6, 7, 8, 10].map(view.toView), [0, 2, 4, 6, 8, 8.5, 9, 11]);
  for (let at = 0; at <= 10; at += 0.05) near(view.fromView(view.toView(at)), at);
});

test("a cut inside a slow stretch counts once and is not stretched", () => {
  const view = timeView([span(3, 5)], 10, [speed(2, 6, 0.5)]);
  assert.equal(view.length, 10);
  assert.equal(view.toView(5), 4);
  assert.deepEqual(view.pieces, [span(0, 2), span(2, 3), span(5, 6), span(6, 10)]);
  near(view.fromView(5), 5.5);
  assert.equal(timeView([span(1, 7)], 10, [speed(2, 6, 0.5)]).length, 4);
});

test("without speeds the timeline is what it was", () => {
  const view = timeView([span(3, 5)], 10, []);
  assert.deepEqual([view.length, view.toView(6), view.fromView(4)], [8, 4, 6]);
  assert.deepEqual(view.pieces, [span(0, 3), span(5, 10)]);
});

test("the preview changes its speed at each border and nowhere else", () => {
  const speeds = [speed(2, 4, 0.5), speed(4, 6, 2)];
  assert.deepEqual([1.9, 2, 3.9, 4, 6].map((at) => rateAt(speeds, at)), [1, 0.5, 0.5, 2, 1]);
  const pace = timeView([], 0, speeds);
  const steps = rateSteps(speeds, pace, 3);
  assert.deepEqual(steps.map(([delay]) => delay), [0, 2, 2, 3]);
  assert.deepEqual(steps.map(([, rate]) => rate), [0.5, 2, 2, 1]);
});

test("the edge of a stretch stays under the pointer while its own length changes the timeline", () => {
  for (const rate of [0.25, 0.5, 0.75, 1.5, 2]) {
    const before = speed(2, 6, rate);
    const view = timeView([], 14, [before]);
    for (const by of [-0.8, 0.6]) {
      const later = speed(2, 6 + draggedBy(before, "end", by, view), rate);
      near(timeView([], 14, [later]).percent(later.endSeconds), ((view.toView(6) + by) / view.length) * 100);
      const sooner = speed(2 + draggedBy(before, "start", by, view), 6, rate);
      near(timeView([], 14, [sooner]).percent(sooner.startSeconds), ((view.toView(2) + by) / view.length) * 100);
    }
    assert.equal(draggedBy(before, "move", 1.5, view), 1.5);
  }
});
