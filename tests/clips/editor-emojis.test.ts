import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import type { ClipOverlay } from "../../src/services/clip-service.ts";
import { QUICK_EMOJIS, emojisIn, tokensOf, withEmojis } from "../../src/components/clips/editor/emojis.ts";
import { layOutText } from "../../src/components/clips/editor/textLook.ts";

test("an emoji made of several characters stays in one piece", () => {
  for (const emoji of ["🔥", "❤️", "👍🏽", "👨‍👩‍👧‍👦", "🇩🇪", "1️⃣", "🏳️‍🌈", "🏴󠁧󠁢󠁳󠁣󠁴󠁿", "🧑🏿‍🚀", "❤️‍🔥"]) {
    assert.deepEqual(tokensOf(`a${emoji}b`), [
      { text: "a", emoji: false },
      { text: emoji, emoji: true },
      { text: "b", emoji: false },
    ]);
  }
  assert.deepEqual(emojisIn("🇩🇪🇫🇷 🔥🔥"), ["🇩🇪", "🇫🇷", "🔥"]);
});

test("digits and signs the clip font knows stay letters", () => {
  assert.deepEqual(emojisIn("1 # * © ™ ♥ ⚔ ☠ äß 日 \n GG"), []);
  assert.deepEqual(emojisIn("♥️ ⚔️"), ["♥️", "⚔️"]);
});

test("every emoji on offer is recognised and offered once", () => {
  for (const emoji of QUICK_EMOJIS) assert.deepEqual(emojisIn(emoji), [emoji]);
  assert.equal(new Set(QUICK_EMOJIS).size, QUICK_EMOJIS.length);
});

test("an emoji takes the room of one line height and splits the words around it", () => {
  const [line] = layOutText("ab🔥c", "left", "top", 10, 1, () => 0.5);
  assert.deepEqual(line.parts, [
    { text: "ab", emoji: false, left: 0 },
    { text: "🔥", emoji: true, left: 1 },
    { text: "c", emoji: false, left: 2 },
  ]);
  assert.equal(line.width, 2.5);
  assert.deepEqual(layOutText("🔥👍🏽", "left", "top", 1.5, 5, () => 1).map(({ text }) => text), ["🔥", "👍🏽"]);
});

test("saving stores every emoji once and leaves the rest alone", async () => {
  const at = { left: 0, top: 0, width: 1, height: 1, startSeconds: 0, endSeconds: 1 };
  const text = (content: string): ClipOverlay => ({
    ...at,
    kind: "text",
    content,
    size: 40,
    colour: 0,
    align: "left",
    vertical: "top",
  });
  const overlays: ClipOverlay[] = [text("GG 🔥💀"), { ...at, kind: "box", colour: 0 }, text("🔥"), text("GG"), text("👻")];
  const asked: string[] = [];
  const stored = await withEmojis(overlays, async (emoji) => {
    asked.push(emoji);
    return emoji === "👻" ? null : `${emoji}.png`;
  });
  assert.deepEqual(asked, ["🔥", "💀", "👻"]);
  assert.deepEqual(stored[0], {
    ...overlays[0],
    emojis: [
      { text: "🔥", image: "🔥.png" },
      { text: "💀", image: "💀.png" },
    ],
  });
  assert.deepEqual(stored[2], { ...overlays[2], emojis: [{ text: "🔥", image: "🔥.png" }] });
  assert.deepEqual([stored[1], stored[3], stored[4]], [overlays[1], overlays[3], overlays[4]]);
});

test("the emoji row has a name in every language", () => {
  for (const language of ["de", "en", "es", "fr", "hi", "it", "pl", "pt", "ru", "tr"]) {
    const file = new URL(`../../src/i18n/translations/${language}.json`, import.meta.url);
    assert.ok(JSON.parse(readFileSync(file, "utf8"))["clips.editor.overlay.emojis"], language);
  }
});
