import { test } from "node:test";
import assert from "node:assert/strict";
import { ownModuleIcon, ownModulesLast, packModsFor, sortByPreviewRank } from "../../src/lib/pack-preview-order.ts";

const names = (list: string[]) => sortByPreviewRank(list, (name) => name);

test("well known mods come first, in their own order", () => {
  assert.deepEqual(names(["Lithium", "Sodium", "Iris Shaders"]), ["Sodium", "Iris Shaders", "Lithium"]);
});

test("libraries and own nrc modules go last", () => {
  assert.deepEqual(
    names(["nrc-client", "Fabric API", "AppleSkin", "Sodium", "Cloth Config API"]),
    ["Sodium", "AppleSkin", "Fabric API", "Cloth Config API", "nrc-client"],
  );
});

test("does not mutate the input", () => {
  const input = ["nrc-client", "Sodium"];
  names(input);
  assert.deepEqual(input, ["nrc-client", "Sodium"]);
});

test("own nrc modules move to the end and everything else keeps its order", () => {
  const sorted = ownModulesLast(["nrc-client", "Lithium", "nrc-cosmetics", "AppleSkin"], (name) => name);
  assert.deepEqual(sorted, ["Lithium", "AppleSkin", "nrc-client", "nrc-cosmetics"]);
});

test("pack mods for a target keep only mods built for that version and loader", () => {
  const mods = [
    { id: "sodium", compatibility: { "1.21.11": { fabric: {} } } },
    { id: "forge-only", compatibility: { "1.21.11": { forge: {} } } },
    { id: "old", compatibility: { "1.20.1": { fabric: {} } } },
    { id: "no-compat" },
  ];
  assert.deepEqual(packModsFor(mods, "1.21.11", "fabric").map((mod) => mod.id), ["sodium"]);
});

test("own nrc modules have a default icon and other mods do not", () => {
  assert.equal(ownModuleIcon("nrc-client"), "/nrc-mod.png");
  assert.equal(ownModuleIcon("sodium"), null);
});
