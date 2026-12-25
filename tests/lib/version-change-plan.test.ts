import { test } from "node:test";
import assert from "node:assert/strict";
import { modName, planVersionChange } from "../../src/lib/version-change-plan.ts";
import type { LocalContentItem } from "../../src/types/profile.ts";
import type { UnifiedVersion } from "../../src/types/unified.ts";

const mod = (name: string, extra: Partial<LocalContentItem> = {}) =>
  ({ filename: `${name}.jar`, modrinth_info: { name, version_id: `${name}-old` }, ...extra }) as LocalContentItem;
const version = (id: string) => ({ id }) as UnifiedVersion;

const plan = (mods: LocalContentItem[], versions: Record<string, UnifiedVersion>, modrinthAnswered = true) => {
  const { updates, unsupported, unknown } = planVersionChange(mods, (m) => versions[m.filename], modrinthAnswered);
  return { updates: updates.map((u) => modName(u.mod)), unsupported: unsupported.map(modName), unknown: unknown.map(modName) };
};

test("mods are updated, turned off or left alone depending on the new version", () => {
  const mods = [mod("Sodium"), mod("Lithium"), mod("Old"), mod("own", { modrinth_info: null })];
  assert.deepEqual(plan(mods, { "Sodium.jar": version("Sodium-new"), "Lithium.jar": version("Lithium-old") }), {
    updates: ["Sodium"],
    unsupported: ["Old"],
    unknown: ["own.jar"],
  });
});

test("no mod is turned off when Modrinth does not answer", () => {
  assert.deepEqual(plan([mod("Sodium")], {}, false), { updates: [], unsupported: [], unknown: ["Sodium"] });
});

test("a CurseForge mod without a newer file is never turned off", () => {
  const fromCurseForge = mod("JEI", { curseforge_info: { fingerprint: 1 } as LocalContentItem["curseforge_info"] });
  assert.deepEqual(plan([fromCurseForge], {}), { updates: [], unsupported: [], unknown: ["JEI"] });
});

test("a disabled mod is updated too, but never listed as turned off or unchecked", () => {
  const disabled = { is_disabled: true };
  const mods = [mod("Sodium", disabled), mod("Old", disabled), mod("own", { ...disabled, modrinth_info: null })];
  assert.deepEqual(plan(mods, { "Sodium.jar": version("Sodium-new") }), { updates: ["Sodium"], unsupported: [], unknown: [] });
});
