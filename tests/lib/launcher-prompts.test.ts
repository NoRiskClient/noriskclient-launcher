import { test } from "node:test";
import assert from "node:assert/strict";
import { activePrompt } from "../../src/lib/launcher-prompts.ts";

const priorities = { legal: 100, "ads-optin": 10 };

test("nothing is shown while no prompt is due", () => {
  assert.equal(activePrompt({}, priorities), null);
  assert.equal(activePrompt({ legal: false, "ads-optin": false }, priorities), null);
});

test("a single due prompt is shown", () => {
  assert.equal(activePrompt({ "ads-optin": true }, priorities), "ads-optin");
});

test("the more important prompt goes first and the other waits", () => {
  assert.equal(activePrompt({ legal: true, "ads-optin": true }, priorities), "legal");
});

test("the waiting prompt comes back once the important one is done", () => {
  assert.equal(activePrompt({ legal: false, "ads-optin": true }, priorities), "ads-optin");
});
