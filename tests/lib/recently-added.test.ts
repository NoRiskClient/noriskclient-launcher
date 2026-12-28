import { test } from "node:test";
import assert from "node:assert/strict";
import { sortByRecentlyAdded } from "../../src/lib/recently-added.ts";

const namesOf = (items: { name: string }[]) => items.map((item) => item.name);

test("the newest item comes first", () => {
  const items = [
    { name: "old", added_at_ms: 1 },
    { name: "new", added_at_ms: 3 },
    { name: "middle", added_at_ms: 2 },
  ];
  assert.deepEqual(namesOf(sortByRecentlyAdded(items)), ["new", "middle", "old"]);
});

test("items with the same time keep the order they were added in, last one first", () => {
  const items = [
    { name: "first", added_at_ms: 5 },
    { name: "second", added_at_ms: 5 },
    { name: "third", added_at_ms: 5 },
  ];
  assert.deepEqual(namesOf(sortByRecentlyAdded(items)), ["third", "second", "first"]);
});

test("items without a time come last", () => {
  const items = [{ name: "unknown" }, { name: "known", added_at_ms: 1 }, { name: "none", added_at_ms: null }];
  assert.equal(namesOf(sortByRecentlyAdded(items))[0], "known");
});
