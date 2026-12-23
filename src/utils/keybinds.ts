import type { GameOption } from "../types/gameOptions";

export const UNBOUND = "key.keyboard.unknown";

export interface MouseNames {
  left: string;
  right: string;
  middle: string;
  button: (number: string) => string;
}

const LEGACY_UNBOUND = "0";
const DEBUG_KEYS = ["key_key.debug.overlay", "key_key.debug.modifier"];
const SHARED_BY_DEFAULT = [DEBUG_KEYS, ["key_key.pickItem", "key_key.spectatorHotbar"]];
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

export const capitalize = (text: string): string => text.replace(/(^|\s)\S/g, (start) => start.toUpperCase());

export const isNamedBinding = (value: string): boolean => NAMED_BINDING.test(value);

function keyName(code: string, onWindows: boolean): string | undefined {
  if (/^Key[A-Z]$/.test(code)) return code.slice("Key".length).toLowerCase();
  if (/^Digit\d$/.test(code)) return code.slice("Digit".length);
  if (/^Numpad\d$/.test(code)) return `keypad.${code.slice("Numpad".length)}`;
  if (/^F([1-9]|1\d|2[0-5])$/.test(code)) return code.toLowerCase();
  if (code === "IntlBackslash") return onWindows ? "world.2" : "world.1";
  return NAME_BY_CODE.get(code);
}

export function keyboardBinding(code: string, onWindows = false): string | null {
  const name = keyName(code, onWindows);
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

const isBound = (value: string): boolean => value !== "" && value !== UNBOUND && value !== LEGACY_UNBOUND;

const needsDebugKey = (key: string): boolean => key.startsWith("key_key.debug.") && !DEBUG_KEYS.includes(key);

const mayShareKey = (a: string, b: string): boolean =>
  a === b || SHARED_BY_DEFAULT.some((keys) => keys.includes(a) && keys.includes(b));

export function clashingKeybinds(options: GameOption[]): Map<string, string[]> {
  const keybinds = options.filter(({ key, value }) => key.startsWith("key_") && isBound(value) && !needsDebugKey(key));

  const clashes = new Map<string, string[]>();
  for (const { key, value } of keybinds) {
    const others = keybinds.filter((other) => other.value === value && !mayShareKey(key, other.key));
    if (others.length > 0) clashes.set(key, others.map((other) => other.key));
  }
  return clashes;
}
