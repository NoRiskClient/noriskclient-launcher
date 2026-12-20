import assert from "node:assert/strict";
import { test } from "node:test";
import { holdPausedLogs } from "../../src/lib/paused-logs.ts";

const lines = (from: number, to: number, processId = "game") =>
  Array.from({ length: to - from + 1 }, (_, i) => ({ processId, n: from + i }));
const numbers = (entries: { n: number }[]) => entries.map((entry) => entry.n);

test("a paused log keeps the lines the live log drops and still gains new ones", () => {
  const all = lines(1, 14);
  let shown = all.slice(0, 10);
  shown = holdPausedLogs(shown, all.slice(2, 12), 20);
  shown = holdPausedLogs(shown, all.slice(4, 14), 20);
  assert.deepEqual(numbers(shown), numbers(all));
  assert.equal(holdPausedLogs(shown, all.slice(4, 14), 20), shown);
});

test("a paused log stands still once it is full, however far the live log moves on", () => {
  const all = lines(1, 60);
  const shown = all.slice(0, 10);
  assert.equal(holdPausedLogs(shown, all.slice(8, 18), 15), shown);
  assert.equal(holdPausedLogs(shown, all.slice(50, 60), 15), shown);
});

test("clearing or switching to another process replaces a paused log", () => {
  const other = lines(1, 3, "other");
  assert.deepEqual(holdPausedLogs(lines(1, 10), [], 20), []);
  assert.equal(holdPausedLogs(lines(1, 10), other, 20), other);
  assert.equal(holdPausedLogs([], other, 20), other);
});
