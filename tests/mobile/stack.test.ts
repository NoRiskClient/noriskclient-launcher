import { test } from "node:test";
import assert from "node:assert/strict";
import { closesOnRelease, isSwipe, startsEdgeSwipe } from "../../src/mobile/stack-gesture.ts";

test("a swipe only starts at the left edge of the screen", () => {
  assert.equal(startsEdgeSwipe(12), true);
  assert.equal(startsEdgeSwipe(120), false);
});

test("a tap at the edge stays a tap, so the back button works", () => {
  assert.equal(isSwipe(20, 24), false);
  assert.equal(isSwipe(20, 40), true);
});

test("pulling the chat more than a third of the way across closes it", () => {
  assert.equal(closesOnRelease(150, 0, 400), true);
});

test("a short slow pull lets the chat slide back", () => {
  assert.equal(closesOnRelease(60, 0.1, 400), false);
});

test("a quick flick to the right closes it even when short", () => {
  assert.equal(closesOnRelease(50, 0.8, 400), true);
});

test("a flick back to the left keeps it open", () => {
  assert.equal(closesOnRelease(200, -0.6, 400), false);
});
