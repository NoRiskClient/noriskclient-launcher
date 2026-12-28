import { test } from "node:test";
import assert from "node:assert/strict";
import { preferredLoaderVersion } from "../../src/utils/loader-version.ts";

test("the newest stable version is preferred over a newer beta", () => {
  assert.equal(
    preferredLoaderVersion(["0.31.0-beta.9", "0.30.2 (stable)", "0.30.1 (stable)"]),
    "0.30.2 (stable)",
  );
});

test("without a stable mark the newest version is preferred", () => {
  assert.equal(preferredLoaderVersion(["21.11.5", "21.11.4"]), "21.11.5");
});

test("an empty list has no preferred version", () => {
  assert.equal(preferredLoaderVersion([]), null);
});
