import { test } from "node:test";
import assert from "node:assert/strict";
import { formatLateness, isLivePost, minutesLate, uploadClock } from "../../src/lib/mcreal.ts";

const moment = { mcRealDate: "2026-11-30", mcRealTime: "18:10:00" };

test("a post within 15 minutes of the McReal moment is on time", () => {
  assert.equal(minutesLate({ ...moment, uploadDate: "2026-11-30", uploadTime: "18:10:30" }), 0);
  assert.equal(minutesLate({ ...moment, uploadDate: "2026-11-30", uploadTime: "18:25:00" }), 0);
});

test("a post more than 15 minutes after the moment is late by the whole delay", () => {
  assert.equal(minutesLate({ ...moment, uploadDate: "2026-11-30", uploadTime: "18:26:00" }), 16);
  assert.equal(minutesLate({ ...moment, uploadDate: "2026-11-30", uploadTime: "21:19:59" }), 189);
});

test("a post after midnight counts the full delay across the date change", () => {
  assert.equal(minutesLate({ ...moment, uploadDate: "2026-12-01", uploadTime: "00:10:00" }), 360);
});

test("upload times with fractions of a second are understood", () => {
  assert.equal(minutesLate({ ...moment, uploadDate: "2026-11-30", uploadTime: "18:40:00.123456" }), 30);
});

test("lateness reads as hours and minutes", () => {
  assert.equal(formatLateness(16), "16m");
  assert.equal(formatLateness(189), "3h 9m");
  assert.equal(formatLateness(120), "2h 0m");
});

test("the upload clock shows hours and minutes", () => {
  assert.equal(uploadClock({ uploadTime: "18:20:43.5" }), "18:20");
});

test("deleted and removed posts are not live", () => {
  assert.equal(isLivePost({ deleted: false, removed: false }), true);
  assert.equal(isLivePost({ deleted: true, removed: false }), false);
  assert.equal(isLivePost({ deleted: false, removed: true }), false);
});
