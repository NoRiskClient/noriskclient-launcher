import { test } from "node:test";
import assert from "node:assert/strict";
import { isInGroup } from "../../src/lib/profile-groups.ts";

test("a group holds its profiles no matter how the group is spelled", () => {
  for (const group of ["MODPACKS", "modpacks", "Modpacks"]) {
    assert.equal(isInGroup(group, "modpacks"), true, group);
  }
  assert.equal(isInGroup("server", "server"), true);
  assert.equal(isInGroup("Bughunter", "bughunter"), true);
});

test("the NRC group holds every name NoRisk profiles ever had", () => {
  for (const group of ["NRC", "NoRiskClient", "NoRisk Client"]) {
    assert.equal(isInGroup(group, "nrc"), true, group);
  }
});

test("a profile without a group is only listed under all", () => {
  assert.equal(isInGroup(null, "all"), true);
  assert.equal(isInGroup(null, "nrc"), false);
  assert.equal(isInGroup(null, "modpacks"), false);
});
