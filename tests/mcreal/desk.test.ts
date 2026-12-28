import { test } from "node:test";
import assert from "node:assert/strict";
import { DESK, fitReel, isFreshWheel, releaseTarget, resist, slideLook, springStep } from "../../src/lib/mcreal-desk.ts";

test("the reel fits a 16:9 slide plus the peek of the next one into the space", () => {
  const fit = fitReel(2000, 900);
  assert.ok(fit.height <= 900 + 1e-6);
  assert.ok(Math.abs(fit.width / fit.slide - DESK.ASPECT) < 1e-9);
});

test("a narrow space limits the reel by its width", () => {
  assert.equal(fitReel(400, 2000).width, 400);
});

test("the focused slide sits at rest and the next one peeks below it veiled", () => {
  assert.deepEqual(slideLook(0, 100), { y: 0, scale: 1, veil: 0 });
  const next = slideLook(1, 100);
  assert.ok(next.y > 100);
  assert.equal(next.veil, DESK.PEEK_VEIL);
});

test("a passed slide shrinks and darkens behind the new one", () => {
  const passed = slideLook(-1, 100);
  assert.ok(passed.scale < 1);
  assert.ok(passed.y < 0);
  assert.equal(passed.veil, DESK.VEIL);
});

test("dragging past either end is damped and capped", () => {
  assert.equal(resist(1.5, 3), 1.5);
  assert.ok(resist(-2, 3) >= -DESK.MAX_OVERSCROLL);
  assert.ok(resist(10, 3) <= 3 + DESK.MAX_OVERSCROLL);
});

test("a short drag snaps back and a longer one or a flick moves one slide", () => {
  assert.equal(releaseTarget(2, 2.1, 0, 5), 2);
  assert.equal(releaseTarget(2, 2.3, 0, 5), 3);
  assert.equal(releaseTarget(2, 2.05, 3, 5), 3);
  assert.equal(releaseTarget(2, 1.7, 0, 5), 1);
});

test("releasing never moves past the first or last slide", () => {
  assert.equal(releaseTarget(0, -0.4, -5, 5), 0);
  assert.equal(releaseTarget(5, 5.4, 5, 5), 5);
});

test("the spring settles on its target", () => {
  let state = { position: 0, velocity: 0 };
  let resting = false;
  for (let frame = 0; frame < 600 && !resting; frame += 1) ({ resting, ...state } = springStep(state, 1, 16));
  assert.ok(resting);
  assert.equal(state.position, 1);
});

test("the spring settles on its target even when frames come slowly", () => {
  for (const dt of [33, 50, 64, 200]) {
    let state = { position: 0, velocity: 0 };
    let resting = false;
    for (let frame = 0; frame < 60 && !resting; frame += 1) {
      ({ resting, ...state } = springStep(state, 1, dt));
      assert.ok(state.position < 1.1, `overshoots to ${state.position} at ${dt} ms`);
    }
    assert.ok(resting, `keeps moving at ${dt} ms`);
    assert.equal(state.position, 1);
  }
});

test("one wheel gesture moves only one slide", () => {
  assert.ok(isFreshWheel(1000, 0));
  assert.ok(!isFreshWheel(1100, 1000));
  assert.ok(isFreshWheel(1200, 1000));
});
