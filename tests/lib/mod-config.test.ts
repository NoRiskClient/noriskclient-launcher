import assert from "node:assert/strict";
import { test } from "node:test";
import { breaksJson } from "../../src/lib/mod-config.ts";

test("a valid json file must stay valid", () => {
  assert.equal(breaksJson("sodium-options.json", '{"a":1}', '{"a":1'), true);
  assert.equal(breaksJson("sodium-options.json", '{"a":1}', '{"a":2}'), false);
});

test("files that were never strict json can be saved", () => {
  assert.equal(breaksJson("a.json", '// note\n{"a":1}', '// note\n{"a":2}'), false);
  assert.equal(breaksJson("a.toml", "{}", "a = 1"), false);
});
