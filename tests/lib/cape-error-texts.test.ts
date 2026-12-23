import { test } from "node:test";
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";

const TRANSLATIONS = new URL("../../src/i18n/translations/", import.meta.url);
const TEMPLATE_MISMATCH = "nrc.cosmetics.custom_cape.error.template_mismatch";

for (const file of readdirSync(TRANSLATIONS)) {
  test(`${file} explains a cape that does not match the template`, () => {
    const texts = JSON.parse(readFileSync(new URL(file, TRANSLATIONS), "utf8"));
    assert.ok(texts[TEMPLATE_MISMATCH]?.trim());
  });
}
