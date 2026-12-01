import { test } from "node:test";
import assert from "node:assert/strict";
import { HIDDEN_USER, isMasked, isStreamerModeActive, maskSensitive, MASKED, redactUserPath } from "../../src/lib/streamer-mode.ts";

test("off never hides anything, even while streaming", () => {
  assert.equal(isStreamerModeActive("off", false), false);
  assert.equal(isStreamerModeActive("off", true), false);
});

test("auto hides only while streaming software runs", () => {
  assert.equal(isStreamerModeActive("auto", false), false);
  assert.equal(isStreamerModeActive("auto", true), true);
});

test("always hides regardless of detection", () => {
  assert.equal(isStreamerModeActive("always", false), true);
  assert.equal(isStreamerModeActive("always", true), true);
});

test("an unknown setting falls back to auto", () => {
  assert.equal(isStreamerModeActive(undefined, true), true);
  assert.equal(isStreamerModeActive(undefined, false), false);
});

test("sensitive text is replaced by a placeholder only while active", () => {
  assert.equal(maskSensitive("hugosmp.dev", true), MASKED);
  assert.equal(maskSensitive("hugosmp.dev", false), "hugosmp.dev");
  assert.notEqual(MASKED.includes("hugosmp"), true);
  assert.equal(isMasked(maskSensitive("hugosmp.dev", true)), true);
  assert.equal(isMasked("hugosmp.dev"), false);
});

test("empty text stays empty so fallbacks still apply", () => {
  assert.equal(maskSensitive("", true), "");
});

test("user folder names are hidden from paths while active", () => {
  assert.equal(redactUserPath("C:\\Users\\sheesh\\AppData\\clips", true), "C:\\Users\\" + HIDDEN_USER + "\\AppData\\clips");
  assert.equal(redactUserPath("c:/users/Max Mustermann/games", true), `c:/users/${HIDDEN_USER}/games`);
  assert.equal(redactUserPath("/Users/max/Library/clips", true), `/Users/${HIDDEN_USER}/Library/clips`);
  assert.equal(redactUserPath("/home/max/.minecraft", true), `/home/${HIDDEN_USER}/.minecraft`);
});

test("paths outside a user folder and inactive mode stay unchanged", () => {
  assert.equal(redactUserPath("D:\\Games\\Minecraft", true), "D:\\Games\\Minecraft");
  assert.equal(redactUserPath("C:\\Users\\sheesh\\clips", false), "C:\\Users\\sheesh\\clips");
});
