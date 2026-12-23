import type { GameOption } from "../types/gameOptions";

export const UNBOUND = "key.keyboard.unknown";

export interface MouseNames {
  left: string;
  right: string;
  middle: string;
  button: (number: string) => string;
}

const LEGACY_UNBOUND = "0";
const NAMED_BINDING = /^(key\.(keyboard|mouse)\.[a-z0-9.]+|scancode\.\d+)(:[A-Z]+)?$/;

const NAME_BY_CODE = new Map(
  Object.entries({
    AltLeft: "left.alt",
    AltRight: "right.alt",
    ArrowDown: "down",
    ArrowLeft: "left",
    ArrowRight: "right",
    ArrowUp: "up",
    Backquote: "grave.accent",
    Backslash: "backslash",
    Backspace: "backspace",
    BracketLeft: "left.bracket",
    BracketRight: "right.bracket",
    CapsLock: "caps.lock",
    Comma: "comma",
    ContextMenu: "menu",
    ControlLeft: "left.control",
    ControlRight: "right.control",
    Delete: "delete",
    End: "end",
    Enter: "enter",
    Equal: "equal",
    Home: "home",
    Insert: "insert",
    MetaLeft: "left.win",
    MetaRight: "right.win",
    Minus: "minus",
    NumLock: "num.lock",
    NumpadAdd: "keypad.add",
    NumpadDecimal: "keypad.decimal",
    NumpadDivide: "keypad.divide",
    NumpadEnter: "keypad.enter",
    NumpadEqual: "keypad.equal",
    NumpadMultiply: "keypad.multiply",
    NumpadSubtract: "keypad.subtract",
    PageDown: "page.down",
    PageUp: "page.up",
    Pause: "pause",
    Period: "period",
    PrintScreen: "print.screen",
    Quote: "apostrophe",
    ScrollLock: "scroll.lock",
    Semicolon: "semicolon",
    ShiftLeft: "left.shift",
    ShiftRight: "right.shift",
    Slash: "slash",
    Space: "space",
    Tab: "tab",
  }),
);

const SYMBOL_BY_NAME = new Map(
  Object.entries({
    apostrophe: "'",
    backslash: "\\",
    comma: ",",
    equal: "=",
    "grave.accent": "`",
    "left.bracket": "[",
    minus: "-",
    period: ".",
    "right.bracket": "]",
    semicolon: ";",
    slash: "/",
    down: "Down Arrow",
    left: "Left Arrow",
    right: "Right Arrow",
    up: "Up Arrow",
    "keypad.add": "Keypad +",
    "keypad.divide": "Keypad /",
    "keypad.equal": "Keypad =",
    "keypad.multiply": "Keypad *",
    "keypad.subtract": "Keypad -",
  }),
);

const SHARED_DEFAULTS = new Map(
  Object.entries({
    "key_key.debug.overlay": "debug",
    "key_key.debug.modifier": "debug",
    "key_key.pickItem": "middle",
    "key_key.spectatorHotbar": "middle",
  }),
);

const capitalize = (text: string): string => text.replace(/(^|\s)\S/g, (start) => start.toUpperCase());

export const isNamedBinding = (value: string): boolean => NAMED_BINDING.test(value);

export function keyboardBinding(code: string, onWindows = false): string | null {
  if (code === "IntlBackslash") return `key.keyboard.world.${onWindows ? 2 : 1}`;
  const plain = /^(?:Key([A-Z])|Digit(\d)|(F(?:[1-9]|1\d|2[0-5])))$/.exec(code);
  const numpad = /^Numpad(\d)$/.exec(code);
  const name = plain
    ? (plain[1] ?? plain[2] ?? plain[3]).toLowerCase()
    : numpad
      ? `keypad.${numpad[1]}`
      : NAME_BY_CODE.get(code);
  return name ? `key.keyboard.${name}` : null;
}

export function mouseBinding(button: number): string {
  return `key.mouse.${["left", "middle", "right"][button] ?? button + 1}`;
}

export function printedLabel(code: string, character: string): string | null {
  if (code.startsWith("Numpad") || [...character].length !== 1 || !character.trim()) return null;
  const upper = character.toUpperCase();
  return [...upper].length === 1 ? upper : character;
}

export function bindingLabel(value: string, layout: ReadonlyMap<string, string>, mouse: MouseNames): string {
  const [binding, modifier] = value.split(":");
  const prefix = modifier && modifier !== "NONE" ? `${capitalize(modifier.toLowerCase())} + ` : "";
  return prefix + (layout.get(binding) ?? plainLabel(binding, mouse));
}

function plainLabel(binding: string, mouse: MouseNames): string {
  const button = /^key\.mouse\.(.+)$/.exec(binding)?.[1];
  if (button === "left" || button === "right" || button === "middle") return mouse[button];
  if (button) return mouse.button(button);
  const name = binding.replace(/^key\.keyboard\./, "");
  return SYMBOL_BY_NAME.get(name) ?? capitalize(name.replace(/\./g, " "));
}

export function clashingKeybinds(options: GameOption[]): Map<string, string[]> {
  const owner = (key: string) => SHARED_DEFAULTS.get(key) ?? key;
  const byValue = new Map<string, string[]>();
  for (const { key, value } of options) {
    if (!key.startsWith("key_") || !value || value === UNBOUND || value === LEGACY_UNBOUND) continue;
    if (key.startsWith("key_key.debug.") && !SHARED_DEFAULTS.has(key)) continue;
    byValue.set(value, [...(byValue.get(value) ?? []), key]);
  }

  const clashes = new Map<string, string[]>();
  for (const keys of byValue.values()) {
    for (const key of keys) {
      const others = keys.filter((other) => owner(other) !== owner(key));
      if (others.length > 0) clashes.set(key, others);
    }
  }
  return clashes;
}
