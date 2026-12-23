import { test } from "node:test";
import assert from "node:assert/strict";
import {
  bindingLabel,
  clashingKeybinds,
  isNamedBinding,
  keyboardBinding,
  mouseBinding,
  printedLabel,
  UNBOUND,
} from "../../src/utils/keybinds.ts";

const MOUSE = { left: "Left Button", right: "Right Button", middle: "Middle Button", button: (n: string) => `Button ${n}` };
const label = (value: string, layout = new Map<string, string>()) => bindingLabel(value, layout, MOUSE);
const option = (key: string, value: string) => ({ key, value });
const clashes = (...options: { key: string; value: string }[]) => Object.fromEntries(clashingKeybinds(options));

const range = (from: number, to: number, name: (n: number) => string) =>
  Array.from({ length: to - from + 1 }, (_, index) => name(from + index));

const MINECRAFT_KEYS = new Set(
  [
    ...range(97, 122, String.fromCharCode),
    ...range(0, 9, String),
    ...range(1, 25, (n) => `f${n}`),
    ...range(0, 9, (n) => `keypad.${n}`),
    ..."add decimal divide enter equal multiply subtract".split(" ").map((name) => `keypad.${name}`),
    ..."apostrophe backslash backspace caps.lock comma delete down end enter equal escape grave.accent".split(" "),
    ..."home insert left left.alt left.bracket left.control left.shift left.win menu minus num.lock".split(" "),
    ..."page.down page.up pause period print.screen right right.alt right.bracket right.control".split(" "),
    ..."right.shift right.win scroll.lock semicolon slash space tab up world.1 world.2".split(" "),
  ].map((name) => `key.keyboard.${name}`),
);

const BROWSER_CODES = [
  ...range(65, 90, (n) => `Key${String.fromCharCode(n)}`),
  ...range(0, 9, (n) => `Digit${n}`),
  ...range(1, 25, (n) => `F${n}`),
  ...range(0, 9, (n) => `Numpad${n}`),
  ..."Add Decimal Divide Enter Equal Multiply Subtract".split(" ").map((name) => `Numpad${name}`),
  ..."AltLeft AltRight ArrowDown ArrowLeft ArrowRight ArrowUp Backquote Backslash Backspace BracketLeft".split(" "),
  ..."BracketRight CapsLock Comma ContextMenu ControlLeft ControlRight Delete End Enter Equal Home".split(" "),
  ..."Insert IntlBackslash MetaLeft MetaRight Minus NumLock PageDown PageUp Pause Period PrintScreen".split(" "),
  ..."Quote ScrollLock Semicolon ShiftLeft ShiftRight Slash Space Tab".split(" "),
];

test("every supported key gets its own name that Minecraft knows", () => {
  const bindings = BROWSER_CODES.map((code) => keyboardBinding(code));
  for (const [index, binding] of bindings.entries()) {
    assert.ok(binding && MINECRAFT_KEYS.has(binding), `${BROWSER_CODES[index]} -> ${binding}`);
  }
  assert.equal(new Set(bindings).size, BROWSER_CODES.length);
});

test("keys get the expected names", () => {
  assert.equal(keyboardBinding("KeyW"), "key.keyboard.w");
  assert.equal(keyboardBinding("Digit4"), "key.keyboard.4");
  assert.equal(keyboardBinding("F11"), "key.keyboard.f11");
  assert.equal(keyboardBinding("Numpad4"), "key.keyboard.keypad.4");
  assert.equal(keyboardBinding("ShiftLeft"), "key.keyboard.left.shift");
  assert.equal(keyboardBinding("ArrowLeft"), "key.keyboard.left");
});

test("the extra key next to left shift has a different name on Windows", () => {
  assert.equal(keyboardBinding("IntlBackslash", false), "key.keyboard.world.1");
  assert.equal(keyboardBinding("IntlBackslash", true), "key.keyboard.world.2");
});

test("keys Minecraft has no name for are refused", () => {
  for (const code of ["", "Unidentified", "F26", "AudioVolumeUp", "Fn", "constructor"]) {
    assert.equal(keyboardBinding(code), null, code);
  }
});

test("mouse buttons are counted like Minecraft counts them", () => {
  assert.deepEqual([0, 1, 2, 3, 4].map(mouseBinding), [
    "key.mouse.left",
    "key.mouse.middle",
    "key.mouse.right",
    "key.mouse.4",
    "key.mouse.5",
  ]);
});

test("old numeric key codes are told apart from names", () => {
  for (const value of ["key.keyboard.w", "key.mouse.4", UNBOUND, "scancode.86", "key.keyboard.k:CONTROL"]) {
    assert.ok(isNamedBinding(value), value);
  }
  for (const value of ["17", "-100", "0", "", "key.keyboard."]) assert.ok(!isNamedBinding(value), value);
});

test("bindings are shown readably", () => {
  assert.equal(label("key.keyboard.w"), "W");
  assert.equal(label("key.keyboard.left.shift"), "Left Shift");
  assert.equal(label("key.keyboard.left"), "Left Arrow");
  assert.equal(label("key.keyboard.slash"), "/");
  assert.equal(label("key.keyboard.keypad.add"), "Keypad +");
  assert.equal(label("key.mouse.left"), "Left Button");
  assert.equal(label("key.mouse.4"), "Button 4");
  assert.equal(label("key.keyboard.k:CONTROL"), "Control + K");
});

test("the label follows what is printed on the keyboard", () => {
  assert.equal(label("key.keyboard.y", new Map([["key.keyboard.y", "Z"]])), "Z");
  assert.equal(label("key.keyboard.x", new Map([["key.keyboard.y", "Z"]])), "X");
});

test("only single visible characters count as printed labels", () => {
  assert.equal(printedLabel("KeyY", "z"), "Z");
  assert.equal(printedLabel("Semicolon", "ö"), "Ö");
  assert.equal(printedLabel("Minus", "ß"), "ß");
  assert.equal(printedLabel("Space", " "), null);
  assert.equal(printedLabel("Equal", "Dead"), null);
  assert.equal(printedLabel("ShiftLeft", "Shift"), null);
  assert.equal(printedLabel("Numpad1", "1"), null);
});

test("two actions on the same key clash", () => {
  assert.deepEqual(
    clashes(
      option("key_key.hotbar.9", "key.keyboard.g"),
      option("key_key.quickActions", "key.keyboard.g"),
      option("key_key.jump", "key.keyboard.space"),
    ),
    { "key_key.hotbar.9": ["key_key.quickActions"], "key_key.quickActions": ["key_key.hotbar.9"] },
  );
});

test("old numeric key codes clash too", () => {
  assert.deepEqual(clashes(option("key_key.use", "17"), option("key_key.forward", "17")), {
    "key_key.use": ["key_key.forward"],
    "key_key.forward": ["key_key.use"],
  });
});

test("unbound keys never clash", () => {
  for (const value of [UNBOUND, "0", ""]) {
    assert.deepEqual(clashes(option("key_a", value), option("key_b", value)), {}, value);
  }
});

test("a different modifier is not a clash", () => {
  assert.deepEqual(clashes(option("key_a", "key.keyboard.k"), option("key_b", "key.keyboard.k:CONTROL")), {});
});

test("options that are not keybinds never clash", () => {
  assert.deepEqual(clashes(option("fov", "1"), option("gamma", "1"), option("key_a", "1")), {});
});

test("keys Minecraft shares by default do not clash with each other", () => {
  assert.deepEqual(
    clashes(
      option("key_key.debug.overlay", "key.keyboard.f3"),
      option("key_key.debug.modifier", "key.keyboard.f3"),
      option("key_key.pickItem", "key.mouse.middle"),
      option("key_key.spectatorHotbar", "key.mouse.middle"),
      option("key_key.debug.crash", "key.keyboard.c"),
      option("key_key.saveToolbarActivator", "key.keyboard.c"),
    ),
    {},
  );
});

test("the debug key itself still clashes with other actions", () => {
  const found = clashes(option("key_key.debug.overlay", "key.keyboard.f3"), option("key_zoom", "key.keyboard.f3"));
  assert.deepEqual(found, { "key_key.debug.overlay": ["key_zoom"], "key_zoom": ["key_key.debug.overlay"] });
});
