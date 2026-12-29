import assert from "node:assert/strict";
import { test } from "node:test";
import { maxHeapOf, memoryAfterCrash, withMaxHeap } from "../../src/lib/memory.ts";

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

test("own Java arguments decide how much memory the game gets", () => {
  assert.equal(maxHeapOf("-Dfoo=bar"), null);
  assert.equal(maxHeapOf("-Xmx6G -Dfoo=bar"), 6144);
  assert.equal(maxHeapOf("-Xmx6g -XX:MaxHeapSize=2048m"), 2048);
  assert.equal(maxHeapOf("-Xmx4294967296"), 4096);
  assert.equal(maxHeapOf("-Xms8G"), null);
});

test("a new maximum replaces the one in the own Java arguments and nothing else", () => {
  assert.equal(withMaxHeap("-Dfoo=bar  -Xmx2G\n-XX:+UseZGC", 4096), "-Dfoo=bar  -Xmx4096M\n-XX:+UseZGC");
  assert.equal(withMaxHeap("-Dfoo=-Xmx2G", 4096), "-Dfoo=-Xmx2G");
});

test("the start size never stays above the new maximum, the game would not start", () => {
  assert.equal(withMaxHeap("-Xms8G -Xmx12G", 4096), "-Xms4096M -Xmx4096M");
  assert.equal(withMaxHeap("-Xms1G", 4096), "-Xms1G");
  assert.equal(withMaxHeap("-Xms8G", 4096), "-Xms4096M");
});
