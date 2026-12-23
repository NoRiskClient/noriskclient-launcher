import { capitalize, isNamedBinding } from "./keybinds.ts";

export const OPTION_GROUPS = ["video", "sound", "controls", "chat", "skin", "other"] as const;
export type OptionGroup = (typeof OPTION_GROUPS)[number];

export type SliderFormat = "percent" | "doublePercent" | "degrees" | "seconds" | "fps" | "guiScale" | "plain";

export interface SliderRange {
  min: number;
  max: number;
  step: number;
  format: SliderFormat;
}

export interface OptionChoice {
  value: string;
  label: string;
}

export type OptionControl =
  | { type: "toggle" }
  | ({ type: "slider" } & SliderRange)
  | { type: "choice"; choices: OptionChoice[] }
  | { type: "keybind" }
  | { type: "text" };

const GROUPS: { group: OptionGroup; keys: string[]; pattern?: RegExp }[] = [
  {
    group: "video",
    keys: [
      "allowBlockAlternatives", "anaglyph3d", "ao", "attackIndicator", "biomeBlendRadius", "bobView",
      "chunkSectionFadeInTime", "cloudRange", "cutoutLeaves", "damageTiltStrength", "darknessEffectScale",
      "debugGuiScale", "enableVsync", "entityDistanceScaling", "entityShadows", "exclusiveFullscreen",
      "fancyGraphics", "fboEnable", "fov", "fovEffectScale", "fullscreen", "fullscreenResolution", "gamma",
      "glintSpeed", "glintStrength", "graphicsMode", "graphicsPreset", "guiScale", "hideLightningFlashes",
      "improvedFog", "improvedTransparency", "inactivityFpsLimit", "maxAnisotropyBit", "maxFps",
      "menuBackgroundBlurriness", "mipmapLevels", "overrideHeight", "overrideWidth", "particles",
      "preferDXGIPresent", "preferredGraphicsBackend", "prioritizeChunkUpdates", "renderClouds",
      "renderDistance", "saturation", "screenEffectScale", "showAutosaveIndicator", "simulationDistance",
      "textureFiltering", "useVbo", "vignette", "weatherRadius",
    ],
  },
  {
    group: "sound",
    keys: ["directionalAudio", "musicFrequency", "musicToast", "showSubtitles", "soundDevice"],
    pattern: /^soundCategory_/,
  },
  {
    group: "controls",
    keys: [
      "allowCursorChanges", "autoJump", "ctrlClickEmulatesRightClick", "discrete_mouse_scroll", "invertXMouse",
      "invertYMouse", "mouseSensitivity", "mouseWheelSensitivity", "operatorItemsTab", "quitShortcuts",
      "rawMouseInput", "rotateWithMinecart", "sprintWindow", "toggleAttack", "toggleCrouch", "toggleSprint",
      "toggleUse", "touchscreen",
    ],
    pattern: /^key_/,
  },
  {
    group: "chat",
    keys: [
      "autoSuggestions", "backgroundForChatOnly", "hideMatchedNames", "narrator", "narratorHotkey",
      "onlyShowSecureChat", "reducedDebugInfo", "saveChatDrafts", "textBackgroundOpacity",
    ],
    pattern: /^chat[A-Z]/,
  },
  { group: "skin", keys: ["mainHand"], pattern: /^modelPart_/ },
];

const PERCENT: SliderRange = { min: 0, max: 1, step: 0.01, format: "percent" };

const PERCENT_KEYS = [
  "chatHeightFocused", "chatHeightUnfocused", "chatLineSpacing", "chatOpacity", "chatScale", "chatWidth",
  "damageTiltStrength", "darknessEffectScale", "fovEffectScale", "gamma", "glintSpeed", "glintStrength",
  "panoramaScrollSpeed", "screenEffectScale", "textBackgroundOpacity",
];

const SLIDERS = new Map<string, SliderRange>([
  ["biomeBlendRadius", { min: 0, max: 7, step: 1, format: "plain" }],
  ["chatDelay", { min: 0, max: 6, step: 0.1, format: "seconds" }],
  ["cloudRange", { min: 2, max: 128, step: 1, format: "plain" }],
  ["entityDistanceScaling", { min: 0.5, max: 5, step: 0.25, format: "percent" }],
  ["fov", { min: -1, max: 1, step: 0.025, format: "degrees" }],
  ["guiScale", { min: 0, max: 10, step: 1, format: "guiScale" }],
  ["maxFps", { min: 10, max: 260, step: 10, format: "fps" }],
  ["menuBackgroundBlurriness", { min: 0, max: 10, step: 1, format: "plain" }],
  ["mipmapLevels", { min: 0, max: 4, step: 1, format: "plain" }],
  ["mouseSensitivity", { min: 0, max: 1, step: 0.005, format: "doublePercent" }],
  ["renderDistance", { min: 2, max: 32, step: 1, format: "plain" }],
  ["simulationDistance", { min: 5, max: 32, step: 1, format: "plain" }],
  ["weatherRadius", { min: 3, max: 10, step: 1, format: "plain" }],
]);

const choices = (...pairs: [string, string][]): OptionChoice[] => pairs.map(([value, label]) => ({ value, label }));

const CHOICES = new Map<string, OptionChoice[]>([
  ["ao", choices(["0", "off"], ["1", "minimum"], ["2", "maximum"])],
  ["attackIndicator", choices(["0", "off"], ["1", "crosshair"], ["2", "hotbar"])],
  ["chatVisibility", choices(["0", "shown"], ["1", "commandsOnly"], ["2", "hidden"])],
  ["difficulty", choices(["0", "peaceful"], ["1", "easy"], ["2", "normal"], ["3", "hard"])],
  ["graphicsMode", choices(["0", "fast"], ["1", "fancy"], ["2", "fabulous"])],
  ["inactivityFpsLimit", choices(["minimized", "minimized"], ["afk", "afk"])],
  ["mainHand", choices(["left", "left"], ["right", "right"])],
  ["narrator", choices(["0", "off"], ["1", "narratesAll"], ["2", "narratesChat"], ["3", "narratesSystem"])],
  ["particles", choices(["0", "all"], ["1", "decreased"], ["2", "minimal"])],
  ["prioritizeChunkUpdates", choices(["0", "threaded"], ["1", "semiBlocking"], ["2", "fullyBlocking"])],
  ["renderClouds", choices(["false", "off"], ["fast", "fast"], ["true", "fancy"])],
]);

export const OPTION_CHOICE_LABELS = [...CHOICES.values()].flat().map((choice) => choice.label);

export const TEXT_CONTROL: OptionControl = { type: "text" };

const isQuoted = (value: string): boolean => value.length >= 2 && value.startsWith('"') && value.endsWith('"');

export const unquote = (value: string): string => (isQuoted(value) ? value.slice(1, -1) : value);

export const quoteLike = (original: string, value: string): string => (isQuoted(original) ? `"${value}"` : value);

export function optionGroup(key: string): OptionGroup {
  return GROUPS.find(({ keys, pattern }) => keys.includes(key) || pattern?.test(key))?.group ?? "other";
}

function sliderRange(key: string): SliderRange | undefined {
  const isPercent = key.startsWith("soundCategory_") || PERCENT_KEYS.includes(key);
  return isPercent ? PERCENT : SLIDERS.get(key);
}

function isWithin({ min, max }: SliderRange, value: string): boolean {
  return /^-?\d+(\.\d+)?$/.test(value) && Number(value) >= min && Number(value) <= max;
}

export function optionControl(key: string, value: string): OptionControl {
  if (key.startsWith("key_")) return isNamedBinding(value) ? { type: "keybind" } : TEXT_CONTROL;

  const known = CHOICES.get(key);
  if (known?.some((choice) => choice.value === unquote(value))) return { type: "choice", choices: known };

  const range = sliderRange(key);
  if (range && isWithin(range, value)) return { type: "slider", ...range };

  return value === "true" || value === "false" ? { type: "toggle" } : TEXT_CONTROL;
}

export function sliderValue(original: string, value: number): string {
  const rounded = Number(value.toFixed(4));
  return Number.isInteger(rounded) && original.includes(".") ? rounded.toFixed(1) : String(rounded);
}

export function sliderLabel(format: SliderFormat, value: number, names: { auto: string; unlimited: string }): string {
  switch (format) {
    case "percent":
      return `${Math.round(value * 100)}%`;
    case "doublePercent":
      return `${Math.round(value * 200)}%`;
    case "degrees":
      return `${Math.round(70 + value * 40)}°`;
    case "seconds":
      return `${Number(value.toFixed(1))}s`;
    case "fps":
      return value >= 260 ? names.unlimited : String(value);
    case "guiScale":
      return value === 0 ? names.auto : String(value);
    default:
      return String(value);
  }
}

export function readableOptionName(key: string): string {
  const words = key
    .replace(/^(key_key\.|key_|soundCategory_|modelPart_)/, "")
    .replace(/[._]+/g, " ")
    .replace(/([a-z\d])([A-Z])/g, "$1 $2")
    .trim();
  return capitalize(words);
}
