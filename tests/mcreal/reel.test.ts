import { test } from "node:test";
import assert from "node:assert/strict";
import {
  createTapTracker,
  heartSparks,
  isNearSlide,
  nearestSlide,
  shouldLoadMore,
  slidesInMotion,
  stackLook,
} from "../../src/lib/mcreal-reel.ts";

test("the reel shows the slide closest to the scroll position", () => {
  assert.equal(nearestSlide(0, 800, 10), 0);
  assert.equal(nearestSlide(1190, 800, 10), 1);
  assert.equal(nearestSlide(1210, 800, 10), 2);
});

test("the reel never points past its last slide", () => {
  assert.equal(nearestSlide(99999, 800, 3), 2);
  assert.equal(nearestSlide(-50, 800, 3), 0);
});

test("a reel without height stays on the first slide", () => {
  assert.equal(nearestSlide(500, 0, 3), 0);
});

test("a slide on screen looks untouched", () => {
  assert.deepEqual(stackLook(0, false), { scale: 1, lift: 0, veil: 0 });
});

test("a slide being covered sinks back and darkens", () => {
  const half = stackLook(-0.5, false);
  assert.ok(half.scale < 1 && half.scale > stackLook(-1, false).scale);
  assert.ok(half.lift < 0);
  assert.ok(half.veil > 0 && half.veil < stackLook(-1, false).veil);
});

test("a slide stops sinking once it is fully covered", () => {
  assert.deepEqual(stackLook(-3, false), stackLook(-1, false));
});

test("with reduced motion a covered slide only darkens", () => {
  const look = stackLook(-0.5, true);
  assert.equal(look.scale, 1);
  assert.equal(look.lift, 0);
  assert.ok(look.veil > 0);
});

test("media loads for the current slide, two behind and three ahead", () => {
  assert.equal(isNearSlide(5, 5), true);
  assert.equal(isNearSlide(3, 5), true);
  assert.equal(isNearSlide(2, 5), false);
  assert.equal(isNearSlide(8, 5), true);
  assert.equal(isNearSlide(9, 5), false);
});

test("more posts load when the viewer is three slides from the end", () => {
  assert.equal(shouldLoadMore({ index: 7, count: 10, hasMore: true, loading: false }), true);
  assert.equal(shouldLoadMore({ index: 6, count: 10, hasMore: true, loading: false }), false);
});

test("no more posts load while loading or when the feed has ended", () => {
  assert.equal(shouldLoadMore({ index: 9, count: 10, hasMore: true, loading: true }), false);
  assert.equal(shouldLoadMore({ index: 9, count: 10, hasMore: false, loading: false }), false);
});

test("two quick taps close together are a double tap", () => {
  const taps = createTapTracker(260, 40);
  assert.equal(taps.tap(1000, 100, 100), "single");
  assert.equal(taps.tap(1200, 110, 95), "double");
});

test("a third tap after a double tap starts over", () => {
  const taps = createTapTracker(260, 40);
  taps.tap(1000, 100, 100);
  taps.tap(1100, 100, 100);
  assert.equal(taps.tap(1200, 100, 100), "single");
});

test("slow taps or taps far apart are single taps", () => {
  const taps = createTapTracker(260, 40);
  taps.tap(1000, 100, 100);
  assert.equal(taps.tap(1400, 100, 100), "single");
  assert.equal(taps.tap(1500, 300, 100), "single");
});

test("a heart burst sends sparks evenly all around", () => {
  const sparks = heartSparks(8, 70);
  assert.equal(sparks.length, 8);
  const angles = sparks.map((spark) => Math.atan2(spark.dy, spark.dx));
  const distinct = new Set(angles.map((angle) => angle.toFixed(3)));
  assert.equal(distinct.size, 8);
  const reaches = sparks.map((spark) => Math.round(Math.hypot(spark.dx, spark.dy)));
  assert.ok(Math.max(...reaches) === 70 && Math.min(...reaches) < 70);
});

test("while swiping only the slide leaving and the slides arriving change", () => {
  assert.deepEqual(slidesInMotion(1200, 800, 10), { from: 0, to: 3 });
});

test("at the top of the reel nothing before the first slide moves", () => {
  assert.deepEqual(slidesInMotion(0, 800, 10), { from: 0, to: 1 });
});

test("at the end of the reel nothing after the last slide moves", () => {
  assert.deepEqual(slidesInMotion(7200, 800, 10), { from: 8, to: 9 });
});
