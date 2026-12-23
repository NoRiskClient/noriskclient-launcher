import assert from "node:assert/strict";
import { test } from "node:test";
import { parseIgnoredFolders, planRestore, type OrphanedProfile } from "../../src/lib/orphaned-profiles.ts";

const orphan = (over: Partial<OrphanedProfile> = {}): OrphanedProfile => ({
  folder: "Lost",
  name: "Lost",
  gameVersion: "1.21.11",
  loader: "fabric",
  lastPlayed: null,
  ...over,
});

test("a folder with a known version can be added as it is", () => {
  assert.deepEqual(planRestore(orphan(), undefined, ["1.21.11"]).restore, { folder: "Lost", gameVersion: "1.21.11", loader: "fabric" });
});

test("a folder without version or loader waits for the player", () => {
  const unknown = orphan({ gameVersion: null, loader: null });
  assert.equal(planRestore(unknown, undefined, ["1.21.11"]).restore, null);
  assert.equal(planRestore(unknown, { selected: true, gameVersion: "1.21.11" }, ["1.21.11"]).restore, null);
  assert.deepEqual(planRestore(unknown, { selected: true, gameVersion: "1.21.11", loader: "vanilla" }, ["1.21.11"]).restore, {
    folder: "Lost",
    gameVersion: "1.21.11",
    loader: "vanilla",
  });
});

test("a version Minecraft does not offer has to be chosen again", () => {
  assert.equal(planRestore(orphan({ gameVersion: "1.20 Pre-release 1" }), undefined, ["1.21.11"]).gameVersion, null);
});

test("the read version is kept while the version list cannot be loaded", () => {
  assert.equal(planRestore(orphan(), undefined, []).gameVersion, "1.21.11");
});

test("the choice of the player wins over what the folder says", () => {
  assert.equal(planRestore(orphan(), { selected: true, loader: "quilt" }, ["1.21.11"]).restore?.loader, "quilt");
});

test("ignored folders are read from storage", () => {
  assert.deepEqual(parseIgnoredFolders(null), []);
  assert.deepEqual(parseIgnoredFolders('["Lost", 1]'), ["Lost"]);
  assert.deepEqual(parseIgnoredFolders("{}"), []);
});
