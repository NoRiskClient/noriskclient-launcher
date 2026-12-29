import { test } from "node:test";
import assert from "node:assert/strict";
import { keepSameSelection, keepUnchanged } from "../../src/lib/keep-unchanged.ts";

const profile = (id: string, name: string) => ({ id, name, settings: { memory: 4096 } });

test("a reload without changes hands back the same list", () => {
  const shown = [profile("a", "Survival"), profile("b", "Skyblock")];
  assert.equal(keepUnchanged(shown, structuredClone(shown)), shown);
});

test("only the changed entry is replaced", () => {
  const shown = [profile("a", "Survival"), profile("b", "Skyblock")];
  const result = keepUnchanged(shown, [profile("a", "Survival"), profile("b", "Hypixel")]);
  assert.equal(result[0], shown[0]);
  assert.equal(result[1].name, "Hypixel");
});

test("added, removed and reordered entries follow the reload", () => {
  const shown = [profile("a", "Survival"), profile("b", "Skyblock")];
  const ids = (list: { id: string }[]) => list.map((entry) => entry.id);
  assert.deepEqual(ids(keepUnchanged(shown, [profile("b", "Skyblock")])), ["b"]);
  assert.deepEqual(ids(keepUnchanged(shown, [profile("b", "Skyblock"), profile("a", "Survival")])), ["b", "a"]);
  assert.deepEqual(ids(keepUnchanged(shown, [...structuredClone(shown), profile("c", "New")])), ["a", "b", "c"]);
});

test("the same filters keep the running search, other filters start a new one", () => {
  const selected = ["1.21.11"];
  assert.equal(keepSameSelection(selected, ["1.21.11"]), selected);
  assert.deepEqual(keepSameSelection(selected, ["26.4.1"]), ["26.4.1"]);
  assert.deepEqual(keepSameSelection([], ["fabric"]), ["fabric"]);
  assert.deepEqual(keepSameSelection(["fabric", "quilt"], ["fabric"]), ["fabric"]);
});
