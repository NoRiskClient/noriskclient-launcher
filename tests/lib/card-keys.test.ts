import { test } from "node:test";
import assert from "node:assert/strict";
import { cardKeys } from "../../src/lib/card-keys.ts";

interface Card { project: string | null; file: string }

const keysOf = (cards: Card[]) => {
  const keys = cardKeys(cards, (card) => card.project, (card) => card.file);
  return cards.map((card) => keys.get(card));
};

test("a mod keeps its card when an update renames the file", () => {
  const [before] = keysOf([{ project: "sodium", file: "sodium-1.jar" }]);
  const [after] = keysOf([{ project: "sodium", file: "sodium-2.jar" }]);
  assert.equal(before, after);
});

test("two files of the same mod get their own cards", () => {
  const keys = keysOf([
    { project: "sodium", file: "sodium-1.jar" },
    { project: "sodium", file: "sodium-2.jar" },
  ]);
  assert.equal(new Set(keys).size, 2);
});

test("files without a project get their own cards", () => {
  const keys = keysOf([{ project: null, file: "a.jar" }, { project: null, file: "b.jar" }]);
  assert.equal(new Set(keys).size, 2);
});
