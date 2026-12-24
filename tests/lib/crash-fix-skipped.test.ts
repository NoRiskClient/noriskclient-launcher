import assert from "node:assert/strict";
import { test } from "node:test";
import { actionInstead } from "../../src/components/modals/crash-analysis-presenter.ts";
import type { CrashAction } from "../../src/types/crash-analysis.ts";

const update: CrashAction = { type: "update_mod", target: "indium", targetVersion: "2.0", label: "Update it", scope: "profile", source: "wiki" };
const disable: CrashAction = { ...update, type: "disable_mod", targetVersion: null, label: null };

test("a mod without a version for this Minecraft can be disabled instead", () => {
  const instead = actionInstead(update, [{ target: "indium", reason: "no_version" }], [update]);
  assert.equal(instead?.type, "disable_mod");
  assert.equal(instead?.target, "indium");
  assert.equal(instead?.label, null);
});

test("other reasons keep the suggested fix", () => {
  assert.equal(actionInstead(update, [{ target: "indium", reason: "up_to_date" }], [update]), null);
  assert.equal(actionInstead(update, [{ target: "indium", reason: "manual_update" }], [update]), null);
});

test("disabling is not offered twice", () => {
  assert.equal(actionInstead(update, [{ target: "indium", reason: "no_version" }], [update, disable]), null);
});
