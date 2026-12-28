import { test } from "node:test";
import assert from "node:assert/strict";
import { findModProblems } from "../../src/lib/fabric-mod-problems.ts";

const report = (solution: string[], details: string[]) =>
  [
    "[12:00:00] [main/INFO]: Loading Minecraft with Fabric Loader",
    "[12:00:01] [main/ERROR]: Incompatible mods found!",
    "net.fabricmc.loader.impl.FormattedException: Some of your mods are incompatible with the game or each other!",
    "A potential solution has been determined, this may resolve your problem:",
    ...solution.map((line) => `\t - ${line}`),
    "More details:",
    ...details.map((line) => `\t - ${line}`),
    "\tat net.fabricmc.loader.impl.FormattedException.ofLocalized(FormattedException.java:51)",
  ].join("\n");

const oldApiReport = report(
  ["Install fabric, any version."],
  [
    "Mod 'Entity Collision FPS Fix' (entitycollisionfpsfix) 2.0.0.0 requires any version of fabric, which is missing!",
    "Mod 'Redy Crosshair internals' (redycrosshair_impl) 1.0.13 requires version 26.4 or later of 'Minecraft' (minecraft), but only the wrong version is present: 26.3!",
  ],
);

test("only the mod that stops the start is named, not a leftover part of a working one", () => {
  assert.deepEqual(findModProblems(oldApiReport, "26.3"), [
    { kind: "old_fabric_api", mod: "Entity Collision FPS Fix 2.0.0.0" },
  ]);
});

test("a four part version that the log redacts as an address is left out", () => {
  assert.deepEqual(findModProblems(oldApiReport.replace("2.0.0.0", "<IP>"), "26.3"), [
    { kind: "old_fabric_api", mod: "Entity Collision FPS Fix" },
  ]);
});

test("before Minecraft 26 the missing fabric mod is the Fabric API", () => {
  assert.deepEqual(findModProblems(oldApiReport, "1.21.11"), [
    { kind: "missing", mod: "Entity Collision FPS Fix 2.0.0.0", other: "Fabric API", needs: "Fabric API" },
  ]);
});

test("addons that need another Sodium and a newer loader are all named", () => {
  const log = report(
    [
      "Replace mod 'Sodium' (sodium) 0.9.2+mc26.2 with version 0.9.4+mc26.2.",
      "Replace mod 'Fabric Loader' (fabricloader) 0.19.5 with version 0.20.1 or later.",
    ],
    [
      "Mod 'Sodium' (sodium) 0.9.2+mc26.2 is incompatible with version 1.11.2 or earlier of mod 'Iris' (iris), yet a conflicting version is present: 1.11.2+mc26.2!",
      "Mod 'Reese's Sodium Options' (reeses-sodium-options) 2.2.9+mc26.2 requires version 0.9.4+mc26.2 of mod 'Sodium' (sodium), but only the wrong version is present: 0.9.2+mc26.2!",
      "Mod 'Sodium Extra' (sodium-extra) 0.9.6+mc26.2 requires version 0.20.1 or later of mod 'Fabric Loader' (fabricloader), but only the wrong version is present: 0.19.5!",
    ],
  );
  assert.deepEqual(findModProblems(log, "26.2"), [
    { kind: "breaks", mod: "Sodium 0.9.2+mc26.2", other: "Iris", present: "1.11.2+mc26.2" },
    { kind: "wrong_version", mod: "Reese's Sodium Options 2.2.9+mc26.2", other: "Sodium", needs: "0.9.4+mc26.2", present: "0.9.2+mc26.2" },
    { kind: "wrong_loader", mod: "Sodium Extra 0.9.6+mc26.2", needs: "≥ 0.20.1", present: "0.19.5" },
  ]);
});

test("a mod for another Minecraft version is named when Fabric wants it replaced", () => {
  const log = report(
    ["Replace mod 'Sodium Extra' (sodium-extra) 0.9.5+mc26.2 with any version that is compatible with:", "\t - minecraft 26.3"],
    ["Mod 'Sodium Extra' (sodium-extra) 0.9.5+mc26.2 requires version 26.2 of 'Minecraft' (minecraft), but only the wrong version is present: 26.3!"],
  );
  assert.deepEqual(findModProblems(log, "26.3"), [{ kind: "wrong_minecraft", mod: "Sodium Extra 0.9.5+mc26.2", present: "26.3" }]);
});

test("a sources jar is named by its file", () => {
  const path = "C:\\Users\\Player\\mod_cache\\static_held_eating-1.0.0-sources.jar";
  const log = `[12:00:01] [main/ERROR]: Incompatible mods found!\nCaused by: ParseMetadataException: Error reading fabric.mod.json file for mod at ${path}: Invalid mod id \${mod_id}:`;
  assert.deepEqual(findModProblems(log), [{ kind: "unreadable", file: "static_held_eating-1.0.0-sources.jar" }]);
});

test("other crashes name no mod", () => {
  assert.deepEqual(findModProblems("java.lang.NullPointerException: x\n\tat a.b.C"), []);
  assert.deepEqual(findModProblems(""), []);
});
