import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { STICKERS, motionCell, motionFrame, stickerBox } from "../../src/components/clips/editor/stickers.ts";
import { frameStart, overlayTint, timeView } from "../../src/components/clips/editor/shared.ts";

const root = new URL("../../", import.meta.url);
const shapeOnScreen = (box: { width: number; height: number }, ratio: number) => (box.width * ratio) / box.height;

test("a new sticker has a box in the shape of its picture on every kind of clip", () => {
  for (const ratio of [16 / 9, 9 / 16, 1]) {
    for (const size of [[512, 512], [1024, 300], [100, 900], [1000, 10]] as [number, number][]) {
      const box = stickerBox(size, ratio);
      assert.ok(Math.abs(shapeOnScreen(box, ratio) / (size[0] / size[1]) - 1) < 1e-9, JSON.stringify([size, ratio, box]));
      assert.ok(box.width > 0 && box.width <= 0.6 && box.height > 0 && box.height <= 0.35 + 1e-9);
    }
  }
  assert.ok(Math.abs(shapeOnScreen(stickerBox(undefined, 2), 2) - 1) < 1e-9);
});

test("every sticker in the list has its picture and a name in every language", () => {
  const drawn = readdirSync(new URL("public/stickers/", root)).map((name) => name.replace(".svg", ""));
  assert.deepEqual([...STICKERS].sort(), drawn.sort());
  const folder = new URL("src/i18n/translations/", root);
  for (const language of readdirSync(folder)) {
    const texts = JSON.parse(readFileSync(new URL(language, folder), "utf8"));
    for (const name of STICKERS) assert.ok(texts[`clips.editor.sticker.${name}`], `${language} ${name}`);
  }
  for (const name of STICKERS) assert.ok(existsSync(new URL(`src-tauri/stickers/${name}.png`, root)), name);
});

test("a sticker has no colour of its own in the timeline", () => {
  const bounds = { left: 0, top: 0, width: 1, height: 1, startSeconds: 0, endSeconds: 1 };
  assert.equal(overlayTint({ kind: "sticker", image: "a.png", ...bounds }, "#123456"), "#123456");
  assert.equal(overlayTint({ kind: "box", colour: 0xff0000, ...bounds }, "#123456"), "#ff0000");
});

const motion = { columns: 2, width: 30, height: 20, delays: [100, 50, 200] };

test("a moving sticker shows each picture for its time and starts over", () => {
  const shown = (ms: number) => motionFrame(motion, ms / 1000);
  assert.deepEqual([-5, 0, 99, 100, 149, 150, 349, 350, 449, 450].map(shown), [0, 0, 0, 1, 1, 2, 2, 0, 0, 1]);
  assert.equal(shown(350 * 1000 + 120), 1);
  assert.equal(motionFrame({ ...motion, delays: [] }, 3), 0);
  assert.deepEqual([0, 1, 2].map((frame) => motionCell(motion, frame)), [[0, 0], [30, 0], [0, 20]]);
});

test("a removed part of the clip does not make a moving sticker jump", () => {
  const view = timeView([{ startSeconds: 2, endSeconds: 5 }], 10);
  const shown = (seconds: number) => motionFrame(motion, view.toView(seconds) - view.toView(1.9));
  assert.deepEqual([shown(1.9), shown(5), shown(5.04), shown(5.05)], [0, 1, 1, 2]);
});

test("the middle of a frame counts from where the frame begins", () => {
  assert.equal(frameStart(6.5 / 60, 60), 0.1);
  assert.equal(frameStart(6 / 60, 60), 0.1);
  assert.equal(frameStart(5.99 / 60, 60), 0.1);
  assert.equal(frameStart(5.9 / 60, 60), 5 / 60);
});
