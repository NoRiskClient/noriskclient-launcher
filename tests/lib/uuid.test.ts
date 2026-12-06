import { test } from "node:test";
import assert from "node:assert/strict";
import { normalizeUuid, sameUuid } from "../../src/lib/uuid.ts";

test("a uuid with and without dashes is the same player", () => {
  assert.equal(sameUuid("26a4fcde-de39-4ff0-8ea1-786582b7d8ee", "26a4fcdede394ff08ea1786582b7d8ee"), true);
});

test("upper and lower case uuids are the same player", () => {
  assert.equal(sameUuid("26A4FCDE-DE39-4FF0-8EA1-786582B7D8EE", "26a4fcde-de39-4ff0-8ea1-786582b7d8ee"), true);
});

test("different uuids are different players", () => {
  assert.equal(sameUuid("26a4fcde-de39-4ff0-8ea1-786582b7d8ee", "0f3c1a2b-9d8e-4f7a-b6c5-d4e3f2a1b0c9"), false);
});

test("nobody is the same as a missing player", () => {
  assert.equal(sameUuid(undefined, "26a4fcde-de39-4ff0-8ea1-786582b7d8ee"), false);
  assert.equal(sameUuid(null, null), false);
});

test("a normalized uuid works as a stable key", () => {
  assert.equal(normalizeUuid("26A4FCDE-DE39-4FF0-8EA1-786582B7D8EE"), "26a4fcdede394ff08ea1786582b7d8ee");
});
