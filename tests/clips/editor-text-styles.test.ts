import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { TEXT_STYLES, familyOf, inkSteps, layOutText, recipeOf, shadeOf, textBox } from "../../src/components/clips/editor/textLook.ts";

const LANGUAGES = ["de", "en", "es", "fr", "hi", "it", "pl", "pt", "ru", "tr"];

test("there are a dozen styles and only the plain one has no recipe", () => {
  assert.equal(TEXT_STYLES.length, 12);
  assert.equal(TEXT_STYLES[0], "plain");
  assert.equal(recipeOf("plain"), null);
  assert.equal(recipeOf(undefined), null);
  assert.equal(recipeOf("toString" as never), null);
  for (const style of TEXT_STYLES.slice(1)) {
    const recipe = recipeOf(style);
    assert.ok(recipe, `${style} has no recipe`);
    assert.match(familyOf(recipe), /SmallCaps/);
  }
});

test("every style has a name in every language", () => {
  for (const language of LANGUAGES) {
    const file = new URL(`../../src/i18n/translations/${language}.json`, import.meta.url);
    const texts = JSON.parse(readFileSync(file, "utf8"));
    const names = TEXT_STYLES.map((style) => texts[`clips.editor.overlay.style.${style}`]);
    assert.ok(names.every(Boolean), `${language} misses a style name`);
    assert.equal(new Set(names).size, TEXT_STYLES.length, `${language} uses one name twice`);
  }
});

test("the second colour is worked out the way the engine does it", () => {
  assert.equal(shadeOf(0xffffff, "contrast"), 0x101014);
  assert.equal(shadeOf(0x000000, "contrast"), 0xffffff);
  assert.equal(shadeOf(0xff3b30, "contrast"), 0xffffff);
  assert.equal(shadeOf(0xff0000, "turned"), 0xffd500);
  assert.equal(shadeOf(0x123456, "colour"), 0x123456);
  assert.notEqual(shadeOf(0x000000, "deep"), 0x000000);
});

test("text breaks after the character that still fits and drops lines without room", () => {
  const lines = layOutText(" abcdef\ng ", "left", "top", 2.5, 3.2, () => 1);
  assert.deepEqual(lines.map((line) => line.text), ["ab", "cd", "ef"]);
  assert.deepEqual(lines.map((line) => line.top), [0, 1, 2]);
  assert.deepEqual(layOutText("ab", "left", "top", 0.5, 0.5, () => 1).map((line) => line.text), ["a"]);
});

test("text sits where its alignment puts it", () => {
  const at = (align: "left" | "center" | "right", vertical: "top" | "center" | "bottom") => {
    const [line] = layOutText("ab", align, vertical, 10, 5, () => 1);
    return [line.left, line.top];
  };
  assert.deepEqual(at("left", "top"), [0, 0]);
  assert.deepEqual(at("center", "center"), [4, 2]);
  assert.deepEqual(at("right", "bottom"), [8, 4]);
});

test("an outline goes all the way round and a sweep ends at its offset", () => {
  const ring = inkSteps({ colour: "contrast", grow: 0.1 });
  assert.ok(ring.some(([x]) => x > 0.099) && ring.some(([x]) => x < -0.099));
  assert.deepEqual(inkSteps({ colour: "deep", right: 0.2, down: 0.1, sweep: true }).at(-1), [0.2, 0.1]);
  assert.deepEqual(inkSteps({ colour: "deep", right: 0.2 }), [[0.2, 0]]);
});

test("a full line breaks at its last space, as it does in the engine", () => {
  const cases: { text: string; width: number; lines: string[] }[] = JSON.parse(
    readFileSync(new URL("./text-wrap.json", import.meta.url), "utf8"),
  );
  for (const { text, width, lines } of cases) {
    const shown = layOutText(text, "left", "top", width, 99, () => 1).map((line) => line.text);
    assert.deepEqual(shown, lines, `${JSON.stringify(text)} at ${width}`);
  }
});

test("the space at a break does not count for the alignment", () => {
  const [first] = layOutText("one two", "right", "top", 6, 5, () => 1);
  assert.deepEqual([first.left, first.width], [3, 3]);
  const [centred] = layOutText("one two", "center", "top", 6, 5, () => 1);
  assert.equal(centred.left, 1.5);
});

test("the preview measures its box in the pixels of the saved picture", () => {
  const overlay = { left: 0.02, top: 0.02, width: 0.31, height: 0.22, size: 80 };
  const box = textBox(overlay, { width: 1280, height: 720 });
  assert.equal(box.size, 53);
  assert.equal(Math.round(box.width * box.size), 398);
  assert.equal(Math.round(box.height * box.size), 159);
  assert.equal(textBox({ ...overlay, size: 48 }, { width: 1920, height: 1080 }).size, 48);
});
