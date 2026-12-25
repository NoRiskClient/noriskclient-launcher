import { test } from "node:test";
import assert from "node:assert/strict";
import { fadeLevel, fadeSteps } from "../../src/components/clips/editor/fades.ts";

test("a fade starts and ends at nothing and leaves the middle alone", () => {
  const fades = { fadeIn: 1, fadeOut: 2 };
  assert.deepEqual([0, 0.5, 1, 5, 8, 9, 10].map((at) => fadeLevel(fades, 10, at)), [0, 0.5, 1, 1, 1, 0.5, 0]);
  assert.equal(fadeLevel({ fadeIn: 0, fadeOut: 0 }, 10, 0), 1);
});

test("fades longer than the clip share it instead of overlapping", () => {
  assert.equal(fadeLevel({ fadeIn: 3, fadeOut: 1 }, 2, 1.5), 1);
  assert.equal(fadeLevel({ fadeIn: 3, fadeOut: 1 }, 2, 0.75), 0.5);
});

test("the sound gets its turning points from wherever playing starts", () => {
  const fades = { fadeIn: 1, fadeOut: 2 };
  assert.deepEqual(fadeSteps(fades, 10, 0), [[0, 0], [1, 1], [8, 1], [10, 0]]);
  assert.deepEqual(fadeSteps(fades, 10, 9), [[0, 0.5], [1, 0]]);
  assert.deepEqual(fadeSteps({ fadeIn: 0, fadeOut: 0 }, 10, 4), [[0, 1]]);
});
