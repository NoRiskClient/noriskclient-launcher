import { test } from "node:test";
import assert from "node:assert/strict";
import { dropTarget, groupByTarget, worldNameOf } from "../../src/lib/dropped-content.ts";

test("a recognized file goes to its own folder, whichever tab is open", () => {
  assert.equal(dropTarget("/a/Faithful.zip", "ResourcePack", "Mod"), "ResourcePack");
  assert.equal(dropTarget("/a/Faithful.zip", "ResourcePack", "ShaderPack"), "ResourcePack");
  assert.equal(dropTarget("/a/sodium.jar", "Mod", null), "Mod");
});

test("a pack with resources and data follows the data pack tab", () => {
  assert.equal(dropTarget("/a/both.zip", "ResourceAndDataPack", "DataPack"), "DataPack");
  assert.equal(dropTarget("/a/both.zip", "ResourceAndDataPack", "Mod"), "ResourcePack");
});

test("a mod that ends in .zip is a mod, except on the data pack tab", () => {
  assert.equal(dropTarget("/a/minimap.zip", "Mod", null), "Mod");
  assert.equal(dropTarget("/a/minimap.zip", "Mod", "ResourcePack"), "Mod");
  assert.equal(dropTarget("/a/terrain.zip", "Mod", "DataPack"), "DataPack");
  assert.equal(dropTarget("/a/sodium.jar", "Mod", "DataPack"), "Mod");
});

test("an unknown zip goes to the open tab, or to the modpack import without a matching one", () => {
  assert.equal(dropTarget("/a/odd.ZIP", "Unknown", "ShaderPack"), "ShaderPack");
  assert.equal(dropTarget("/a/odd.zip", "Unknown", "Mod"), "Modpack");
  assert.equal(dropTarget("/a/odd.zip", "Unknown", null), "Modpack");
  assert.equal(dropTarget("/a/notes.txt", "Unknown", "ResourcePack"), "Unknown");
});

test("a world is named after its folder or its zip", () => {
  assert.equal(worldNameOf("/a/Castle Map.ZIP"), "Castle Map");
  assert.equal(worldNameOf("C:\\maps\\Castle v1.2"), "Castle v1.2");
});

test("a mixed drop is split by target", () => {
  const groups = groupByTarget(
    ["/a/one.jar", "/a/pack.zip", "/a/two.jar"],
    ["Mod", "ResourcePack", "Mod"],
    "Mod",
  );
  assert.deepEqual(Object.fromEntries(groups), {
    Mod: ["/a/one.jar", "/a/two.jar"],
    ResourcePack: ["/a/pack.zip"],
  });
});
