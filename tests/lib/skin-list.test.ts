import assert from "node:assert/strict";
import test from "node:test";
import { skinsMissingFrom } from "../../src/utils/skin-list.ts";
import type { MinecraftSkin, SkinVariant } from "../../src/types/localSkin.ts";

const skin = (name: string, image: string, variant: SkinVariant = "classic"): MinecraftSkin => ({
  id: name,
  name,
  base64_data: image,
  variant,
  added_at: "2026-12-23T00:00:00Z",
});

test("a skin saved in both places is shown once", () => {
  const missing = skinsMissingFrom([skin("Grape", "aaa")], [skin("Grape in game", "aaa"), skin("Lava", "bbb")]);
  assert.deepEqual(missing.map(({ name }) => name), ["Lava"]);
});

test("the same picture with other arms is a skin of its own", () => {
  const missing = skinsMissingFrom([skin("Wide", "aaa")], [skin("Slim", "aaa", "slim")]);
  assert.deepEqual(missing.map(({ name }) => name), ["Slim"]);
});
