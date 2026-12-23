import { test } from "node:test";
import assert from "node:assert/strict";
import {
  optionControl,
  optionGroup,
  quoteLike,
  readableOptionName,
  sliderLabel,
  sliderValue,
  unquote,
} from "../../src/utils/game-option-catalog.ts";

const NAMES = { auto: "Auto", unlimited: "Unlimited" };
const controlType = (key: string, value: string) => optionControl(key, value).type;

test("known options land in their group", () => {
  const expected = {
    renderDistance: "video",
    soundCategory_master: "sound",
    showSubtitles: "sound",
    mouseSensitivity: "controls",
    "key_key.attack": "controls",
    "key_Auto Detect Kit": "controls",
    chatOpacity: "chat",
    modelPart_cape: "skin",
    mainHand: "skin",
  };
  for (const [key, group] of Object.entries(expected)) assert.equal(optionGroup(key), group, key);
});

test("unknown options land in other", () => {
  for (const key of ["version", "someMod.setting", "chatter", "keyboardLayout", "constructor"]) {
    assert.equal(optionGroup(key), "other", key);
  }
});

test("plain true and false become a toggle, also for unknown options", () => {
  assert.equal(controlType("enableVsync", "true"), "toggle");
  assert.equal(controlType("someMod.setting", "false"), "toggle");
});

test("quoted true and false are not a toggle", () => {
  assert.equal(controlType("someMod.setting", '"true"'), "text");
});

test("clouds are a choice in the old and the new format", () => {
  for (const value of ["true", '"true"', '"false"', "fast"]) {
    assert.equal(controlType("renderClouds", value), "choice", value);
  }
});

test("smooth lighting is a choice as a number and a toggle as a boolean", () => {
  assert.equal(controlType("ao", "2"), "choice");
  assert.equal(controlType("ao", "true"), "toggle");
});

test("a choice the launcher does not know stays editable as text", () => {
  assert.equal(controlType("particles", "7"), "text");
  assert.equal(controlType("inactivityFpsLimit", '"never"'), "text");
});

test("numbers inside the range become a slider", () => {
  assert.equal(controlType("soundCategory_master", "0.12443087748344371"), "slider");
  assert.equal(controlType("fov", "-0.5"), "slider");
  assert.equal(controlType("renderDistance", "32"), "slider");
});

test("numbers outside the range stay text so they are not cut off", () => {
  assert.equal(controlType("gamma", "5.0"), "text");
  assert.equal(controlType("renderDistance", "64"), "text");
});

test("values that are not a number never become a slider", () => {
  for (const value of ["", " ", "abc", "NaN", "0x1"]) assert.equal(controlType("gamma", value), "text", value);
});

test("everything else is text", () => {
  assert.equal(controlType("lang", "en_us"), "text");
  assert.equal(controlType("someMod.setting", "0.5"), "text");
});

test("keybinds are captured in new versions and typed as numbers in old ones", () => {
  assert.equal(controlType("key_key.attack", "key.mouse.left"), "keybind");
  assert.equal(controlType("key_key.jump", "key.keyboard.unknown"), "keybind");
  assert.equal(controlType("key_key.attack", "-100"), "text");
});

test("quotes are hidden from the choice and put back on save", () => {
  assert.equal(unquote('"fancy"'), "fancy");
  assert.equal(unquote("right"), "right");
  assert.equal(unquote('"'), '"');
  assert.equal(quoteLike('"right"', "left"), '"left"');
  assert.equal(quoteLike("right", "left"), "left");
});

test("slider values keep the number format of the file", () => {
  assert.equal(sliderValue("16", 12), "12");
  assert.equal(sliderValue("0.5", 1), "1.0");
  assert.equal(sliderValue("0.5", 0.30000000000000004), "0.3");
  assert.equal(sliderValue("0.5", 0.025), "0.025");
  assert.equal(sliderValue("0.5", -0), "0.0");
});

test("slider labels match what Minecraft shows", () => {
  assert.equal(sliderLabel("percent", 0.12443, NAMES), "12%");
  assert.equal(sliderLabel("doublePercent", 0.5, NAMES), "100%");
  assert.equal(sliderLabel("degrees", 0, NAMES), "70°");
  assert.equal(sliderLabel("degrees", 0.5, NAMES), "90°");
  assert.equal(sliderLabel("degrees", 1, NAMES), "110°");
  assert.equal(sliderLabel("seconds", 1.5, NAMES), "1.5s");
  assert.equal(sliderLabel("fps", 120, NAMES), "120");
  assert.equal(sliderLabel("fps", 260, NAMES), "Unlimited");
  assert.equal(sliderLabel("guiScale", 0, NAMES), "Auto");
  assert.equal(sliderLabel("guiScale", 3, NAMES), "3");
  assert.equal(sliderLabel("plain", 16, NAMES), "16");
});

test("option names become readable", () => {
  const expected = {
    renderDistance: "Render Distance",
    "key_key.attack": "Attack",
    "key_key.hotbar.1": "Hotbar 1",
    "key_key.debug.showHitboxes": "Debug Show Hitboxes",
    "key_Open Closest Player Profile": "Open Closest Player Profile",
    "key_key.voice_chat": "Voice Chat",
    modelPart_left_sleeve: "Left Sleeve",
  };
  for (const [key, name] of Object.entries(expected)) assert.equal(readableOptionName(key), name);
});
