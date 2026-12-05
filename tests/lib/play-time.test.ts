import { test } from "node:test";
import assert from "node:assert/strict";
import { formatPlayTime, splitDuration } from "../../src/lib/play-time.ts";

const SECOND = 1000;
const MINUTE = 60 * SECOND;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

test("a few seconds stay seconds", () => {
  assert.deepEqual(splitDuration(42 * SECOND), { seconds: 42 });
});

test("every unit from days down to seconds is filled", () => {
  assert.deepEqual(splitDuration(3 * DAY + 4 * HOUR + 5 * MINUTE + 6 * SECOND), { days: 3, hours: 4, minutes: 5, seconds: 6 });
});

test("days keep counting past a week, a month and a year", () => {
  assert.deepEqual(splitDuration(400 * DAY), { days: 400 });
});

test("empty units are left out", () => {
  assert.deepEqual(splitDuration(7 * DAY + 30 * SECOND), { days: 7, seconds: 30 });
});

test("zero playtime shows zero seconds", () => {
  assert.deepEqual(splitDuration(0), { seconds: 0 });
});

test("partial seconds are dropped", () => {
  assert.deepEqual(splitDuration(MINUTE + 999), { minutes: 1 });
});

test("playtime reads like a timer", () => {
  assert.equal(formatPlayTime(136 * DAY + 21 * HOUR + 12 * MINUTE + 34 * SECOND), "136d 21h 12m 34s");
});
