import { test, beforeEach, mock } from "node:test";
import assert from "node:assert/strict";
import type { VanillaCape } from "../../src/types/vanillaCapes.ts";

const requests: string[] = [];
let mojangFails = false;

const cape = (id: string, equipped: boolean): VanillaCape => ({
  id, name: id, url: `https://textures.minecraft.net/${id}`, equipped, active: equipped, category: "unknown",
});

(globalThis as any).window = {
  __TAURI_INTERNALS__: {
    invoke: async (command: string) => {
      requests.push(command);
      if (command === "equip_vanilla_cape") return null;
      if (mojangFails) throw new Error("429 Too Many Requests");
      return [cape("migrator", true), cape("vanilla", false)];
    },
  },
};

const { equipVanillaCape, getEquippedVanillaCape, getOwnedVanillaCapes, retryOwnedVanillaCapes } = await import("../../src/services/vanilla-cape-service.ts");

mock.timers.enable({ apis: ["Date"] });
let account = 0;
let player = "";

beforeEach(() => {
  player = `player-${account++}`;
  requests.length = 0;
  mojangFails = false;
});

test("opening the play tab again and again asks Mojang once", async () => {
  await Promise.all([getEquippedVanillaCape(player), getOwnedVanillaCapes(player)]);
  for (let i = 0; i < 20; i++) await getEquippedVanillaCape(player);
  assert.equal(requests.length, 1);
});

test("a cape changed elsewhere shows up after five minutes", async () => {
  await getOwnedVanillaCapes(player);
  mock.timers.tick(5 * 60_000);
  await getOwnedVanillaCapes(player);
  assert.equal(requests.length, 2);
});

test("a freshly equipped cape is known without asking again", async () => {
  await getOwnedVanillaCapes(player);
  await equipVanillaCape("vanilla");
  assert.equal((await getEquippedVanillaCape(player))?.id, "vanilla");
  await equipVanillaCape(null);
  assert.equal(await getEquippedVanillaCape(player), null);
  assert.deepEqual(requests, ["get_owned_vanilla_capes", "equip_vanilla_cape", "equip_vanilla_cape"]);
});

test("a refused request is not repeated for a minute", async () => {
  mojangFails = true;
  for (let i = 0; i < 5; i++) await assert.rejects(getEquippedVanillaCape(player));
  assert.equal(requests.length, 1);
  mojangFails = false;
  mock.timers.tick(60_000);
  assert.equal((await getEquippedVanillaCape(player))?.id, "migrator");
});

test("another account gets its own capes", async () => {
  await getOwnedVanillaCapes(player);
  await getOwnedVanillaCapes(`${player}-other`);
  assert.equal(requests.length, 2);
});

test("trying again after a refused request asks Mojang at once", async () => {
  mojangFails = true;
  await assert.rejects(getOwnedVanillaCapes(player));
  mojangFails = false;
  assert.equal((await retryOwnedVanillaCapes(player)).length, 2);
  await retryOwnedVanillaCapes(player);
  assert.equal(requests.length, 2);
});
