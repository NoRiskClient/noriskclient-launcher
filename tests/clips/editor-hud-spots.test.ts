import { test } from "node:test";
import assert from "node:assert/strict";
import { GUI_SCALES, HUD_SPOTS, guiScale, hudBox } from "../../src/components/clips/editor/hudSpots.ts";
import { MIN_BOX } from "../../src/components/clips/editor/shared.ts";

const WIDE = 16 / 9;
const near = (value: number, wanted: number) => assert.ok(Math.abs(value - wanted) < 0.002, `${value} is not ${wanted}`);

test("the automatic scale is the largest one Minecraft would pick", () => {
  assert.equal(guiScale(null, 1280, 720), 3);
  assert.equal(guiScale(null, 1920, 1080), 4);
  assert.equal(guiScale(null, 2560, 1440), 6);
  assert.equal(guiScale(null, 3840, 2160), 9);
  assert.equal(guiScale(null, 854, 480), 2);
});

test("a chosen scale is kept unless the picture is too small for it", () => {
  assert.equal(guiScale(2, 1920, 1080), 2);
  assert.equal(guiScale(4, 1280, 720), 3);
  assert.equal(guiScale(3, 200, 100), 1);
});

test("the chat box covers the 320 pixels of chat above the hotbar", () => {
  const box = hudBox("chat", 2, WIDE, 1080);
  assert.equal(box.left, 0);
  near(box.width, (332 * 2) / 1920);
  near(box.top, 1 - (140 * 2) / 1080);
  near(box.top + box.height, 1 - (39 * 2) / 1080);
});

test("the coordinates sit in the top left corner", () => {
  const box = hudBox("coordinates", 3, WIDE, 1080);
  assert.deepEqual([box.left, box.top], [0, 0]);
  near(box.width, (260 * 3) / 1920);
  near(box.height, (160 * 3) / 1080);
});

test("the scoreboard touches the right edge and covers fifteen lines around the middle", () => {
  const box = hudBox("scoreboard", 3, WIDE, 1080);
  near(box.left + box.width, 1);
  near(box.width, (145 * 3) / 1920);
  assert.ok(box.top <= 0.5 - (100 * 3) / 1080);
  assert.ok(box.top + box.height >= 0.5 + (45 * 3) / 1080);
});

test("a wider picture keeps the size in pixels and only shrinks the share", () => {
  const normal = hudBox("chat", 3, WIDE, 1080);
  const ultra = hudBox("chat", 3, 21 / 9, 1080);
  assert.equal(ultra.height, normal.height);
  near(ultra.width * (21 / 9), normal.width * WIDE);
});

test("every box stays inside the picture, whatever its shape", () => {
  for (const { spot } of HUD_SPOTS) {
    for (const scale of GUI_SCALES) {
      for (const ratio of [9 / 16, 1, 4 / 3, WIDE, 32 / 9]) {
        for (const height of [0, 144, 480, 720, 1080, 1440, 2160]) {
          const box = hudBox(spot, scale, ratio, height);
          const name = `${spot} ${scale} ${ratio} ${height} ${JSON.stringify(box)}`;
          assert.ok(Object.values(box).every(Number.isFinite), name);
          assert.ok(box.left >= 0 && box.top >= 0, name);
          assert.ok(box.width >= MIN_BOX && box.height >= MIN_BOX, name);
          assert.ok(box.left + box.width <= 1.000001 && box.top + box.height <= 1.000001, name);
        }
      }
    }
  }
});
