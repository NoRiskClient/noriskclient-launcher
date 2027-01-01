import { test } from "node:test";
import assert from "node:assert/strict";
import { licenseName } from "../../src/lib/license-name.ts";

test("a license with a name keeps it", () => {
  assert.equal(licenseName({ id: "MIT", name: "MIT License" }), "MIT License");
});

test("a custom license without a name gets a readable one from its id", () => {
  assert.equal(licenseName({ id: "LicenseRef-Polyform-Shield-1.0.0", name: "" }), "Polyform Shield 1.0.0");
  assert.equal(licenseName({ id: "LicenseRef-All-Rights-Reserved", name: "" }), "All Rights Reserved");
});

test("a known license without a name shows its id", () => {
  assert.equal(licenseName({ id: "LGPL-3.0-only", name: "" }), "LGPL-3.0-only");
});
