import { test } from "node:test";
import assert from "node:assert/strict";
import { finalProfileName } from "../../src/lib/profile-name.ts";

test("drops trailing dots and spaces instead of rejecting the name", () => {
  assert.equal(finalProfileName("Fabric 26.4 awdd "), "Fabric 26.4 awdd");
  assert.equal(finalProfileName("My Profile..."), "My Profile");
  assert.equal(finalProfileName("  Survival . . "), "Survival");
});

test("keeps dots and spaces inside the name", () => {
  assert.equal(finalProfileName("Fabric 1.21.11"), "Fabric 1.21.11");
});

test("a name of only dots and spaces becomes empty", () => {
  assert.equal(finalProfileName(" . . "), "");
});
