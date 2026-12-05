import { test } from "node:test";
import assert from "node:assert/strict";
import { isPaused, nextResume, pauseSlots, readPauses, resumeAll, resumeSlot } from "../../src/lib/ads-pause.ts";

const NOW = 1_000_000;

test("a pause only hides the slots that were picked", () => {
  const pauses = pauseSlots({}, ["play-news"], NOW + 10);
  assert.equal(isPaused(pauses, "play-news", NOW), true);
  assert.equal(isPaused(pauses, "friends-rail", NOW), false);
});

test("a pause ends at its time", () => {
  const pauses = pauseSlots({}, ["log-rail"], NOW + 10);
  assert.equal(isPaused(pauses, "log-rail", NOW + 10), false);
});

test("pausing again keeps the other slots paused", () => {
  const first = pauseSlots({}, ["play-news"], NOW + 10);
  const both = pauseSlots(first, ["friends-rail"], NOW + 20);
  assert.equal(isPaused(both, "play-news", NOW), true);
  assert.equal(isPaused(both, "friends-rail", NOW + 15), true);
});

test("resuming clears every slot", () => {
  assert.equal(isPaused(resumeAll(), "play-news", NOW), false);
  assert.equal(isPaused(resumeAll(), "log-rail", NOW), false);
});

test("resuming one slot keeps the others paused", () => {
  const pauses = resumeSlot(pauseSlots({}, ["play-news", "log-rail"], NOW + 10), "play-news");
  assert.equal(isPaused(pauses, "play-news", NOW), false);
  assert.equal(isPaused(pauses, "log-rail", NOW), true);
});

test("the next resume is the earliest running pause", () => {
  const pauses = { "play-news": NOW + 30, "log-rail": NOW + 10, "friends-rail": NOW - 5 };
  assert.equal(nextResume(pauses, NOW), NOW + 10);
  assert.equal(nextResume({}, NOW), null);
});

test("stored pauses drop ended entries and garbage", () => {
  const raw = JSON.stringify({ "play-news": NOW + 10, "log-rail": NOW - 1, "friends-rail": "x" });
  assert.deepEqual(readPauses(raw, NOW), { "play-news": NOW + 10 });
  assert.deepEqual(readPauses("not json", NOW), {});
  assert.deepEqual(readPauses(null, NOW), {});
});

test("an old single pause still pauses every slot", () => {
  const pauses = readPauses(String(NOW + 10), NOW, ["play-news", "friends-rail"]);
  assert.deepEqual(pauses, { "play-news": NOW + 10, "friends-rail": NOW + 10 });
});
