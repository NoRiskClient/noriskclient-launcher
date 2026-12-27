import assert from "node:assert/strict";
import { test } from "node:test";
import { memoryAfterCrash } from "../../src/lib/memory.ts";

const suggestion = (full: "game" | "pc", currentGb: number, defaultGb: number, systemGb: number) => {
  const mb = memoryAfterCrash(full, currentGb * 1024, defaultGb * 1024, systemGb * 1024);
  return mb === null ? null : mb / 1024;
};

test("a full game gets more memory without taking over the PC", () => {
  assert.equal(suggestion("game", 1, 4, 16), 4);
  assert.equal(suggestion("game", 4, 6, 32), 6);
  assert.equal(suggestion("game", 2, 2, 7.8), 4);
  assert.equal(suggestion("game", 7, 4, 16), 8);
});

test("a full game gets no more than half of the PC", () => {
  assert.equal(suggestion("game", 4, 2, 7.8), null);
  assert.equal(suggestion("game", 12, 4, 16), null);
});

test("a full PC never gets a suggestion for more", () => {
  assert.equal(suggestion("pc", 12, 4, 16), 4);
  assert.equal(suggestion("pc", 4, 4, 16), null);
  assert.equal(suggestion("pc", 2, 4, 16), null);
});
