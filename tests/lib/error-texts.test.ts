import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";

const folder = new URL("../../src/i18n/translations/", import.meta.url);
const argsPerKey: Record<string, number> = {
  "errors.server_unreachable": 2,
  "errors.file_in_use": 1,
  "errors.sources_jar": 1,
  "errors.pack_files_missing": 2,
};

test("errors of the backend fill their numbered placeholders in every language", () => {
  for (const file of readdirSync(folder)) {
    const texts = JSON.parse(readFileSync(new URL(file, folder), "utf8"));
    for (const [key, count] of Object.entries(argsPerKey)) {
      const placeholders = [...texts[key].matchAll(/\{\{(.+?)\}\}/g)].map((match) => match[1]).sort();
      assert.deepEqual(placeholders, Array.from({ length: count }, (_, index) => String(index)), `${file} ${key}`);
    }
  }
});
