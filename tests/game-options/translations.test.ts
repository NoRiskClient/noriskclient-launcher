import { test } from "node:test";
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { OPTION_CHOICE_LABELS, OPTION_GROUPS } from "../../src/utils/game-option-catalog.ts";

const PREFIX = "profiles.settings.gameOptions";
const FOLDER = new URL("../../src/i18n/translations/", import.meta.url);

const languages = new Map(
  readdirSync(FOLDER).map((file) => {
    const texts: Record<string, string> = JSON.parse(readFileSync(new URL(file, FOLDER), "utf8"));
    const own = Object.entries(texts).filter(([key]) => key.startsWith(PREFIX));
    return [file.replace(".json", ""), new Map(own)] as const;
  }),
);
const english = languages.get("en")!;
const placeholders = (text: string) => (text.match(/\{\{\w+\}\}/g) ?? []).sort();

test("every language has every game options text", () => {
  assert.equal(languages.size, 10);
  for (const [language, texts] of languages) {
    assert.deepEqual([...texts.keys()].sort(), [...english.keys()].sort(), language);
    for (const [key, text] of texts) assert.ok(text.trim(), `${language}: ${key} is empty`);
  }
});

test("every translation keeps the placeholders", () => {
  for (const [language, texts] of languages) {
    for (const [key, text] of texts) {
      assert.deepEqual(placeholders(text), placeholders(english.get(key)!), `${language}: ${key}`);
    }
  }
});

test("every group and every choice has a text", () => {
  for (const group of ["all", ...OPTION_GROUPS]) assert.ok(english.has(`${PREFIX}.groups.${group}`), group);
  for (const label of ["auto", "unlimited", ...OPTION_CHOICE_LABELS]) {
    assert.ok(english.has(`${PREFIX}.choices.${label}`), label);
  }
});
