import type { ClipTextAlign, ClipTextStyle, ClipTextVertical } from "../../../services/clip-service";
import recipes from "./textStyles.json" with { type: "json" };

type Typeface = "small" | "bold" | "hand" | "pixel" | "retro";

export type Shade = "colour" | "contrast" | "deep" | "pale" | "turned" | "black";

export interface Ink {
  colour: Shade;
  right?: number;
  down?: number;
  grow?: number;
  blur?: number;
  sweep?: boolean;
  strength?: number;
}

interface Recipe {
  font: Typeface;
  fill: Shade[];
  plate?: { colour: Shade; side: number; above: number; round: number };
  inks: Ink[];
}

export type StyledLook = Exclude<ClipTextStyle, "plain">;

const RECIPES = recipes as unknown as Record<StyledLook, Recipe>;

export const TEXT_STYLES: ClipTextStyle[] = ["plain", ...(Object.keys(recipes) as StyledLook[])];

const FAMILIES: Record<Typeface, string> = {
  small: "SmallCaps, monospace",
  bold: '"NRC Clip Bold", SmallCaps, monospace',
  hand: '"NRC Clip Hand", SmallCaps, monospace',
  pixel: '"NRC Clip Pixel", SmallCaps, monospace',
  retro: '"NRC Clip Retro", SmallCaps, monospace',
};

const RING = 24;
const SWEEP = 24;
const BRIGHT = 0.4;
const DARK = 0.12;
const GREY = 0.15;
const TURN = 50;

export const GRADIENT = [0.2, 0.8];

export function recipeOf(style: ClipTextStyle | undefined): Recipe | null {
  return style && style !== "plain" && TEXT_STYLES.includes(style) ? RECIPES[style] : null;
}

export function familyOf(recipe: Recipe): string {
  return FAMILIES[recipe.font];
}

type Parts = [number, number, number];

function split(colour: number): Parts {
  return [(colour >> 16) & 0xff, (colour >> 8) & 0xff, colour & 0xff];
}

function join(parts: number[]): number {
  return parts.reduce((sum, part) => (sum << 8) | Math.min(255, Math.max(0, Math.round(part))), 0);
}

function mix(colour: number, other: number, share: number): number {
  const to = split(other);
  return join(split(colour).map((from, index) => from + (to[index] - from) * share));
}

function brightness(colour: number): number {
  const [red, green, blue] = split(colour);
  return (0.2126 * red + 0.7152 * green + 0.0722 * blue) / 255;
}

function turned(colour: number): number {
  const [red, green, blue] = split(colour);
  const high = Math.max(red, green, blue);
  const spread = high - Math.min(red, green, blue);
  if (high <= 0 || spread / high < GREY) {
    return mix(colour, brightness(colour) >= BRIGHT ? 0x000000 : 0xffffff, 0.45);
  }
  const sector =
    high === red ? (green - blue) / spread : high === green ? 2 + (blue - red) / spread : 4 + (red - green) / spread;
  const hue = (((sector * 60 + TURN) % 360) + 360) % 360 / 60;
  return join(
    [5, 3, 1].map((offset) => {
      const at = (offset + hue) % 6;
      return high - spread * Math.min(1, Math.max(0, Math.min(at, 4 - at)));
    }),
  );
}

export function shadeOf(colour: number, shade: Shade): number {
  switch (shade) {
    case "contrast":
      return brightness(colour) >= BRIGHT ? 0x101014 : 0xffffff;
    case "deep":
      return brightness(colour) < DARK ? mix(colour, 0xffffff, 0.55) : mix(colour, 0x000000, 0.7);
    case "pale":
      return mix(colour, 0xffffff, 0.8);
    case "turned":
      return turned(colour);
    case "black":
      return 0x000000;
    default:
      return colour;
  }
}

export function inkSteps(ink: Ink): [number, number][] {
  const { right = 0, down = 0, grow = 0 } = ink;
  if (ink.sweep) {
    return Array.from({ length: SWEEP }, (_, step) => {
      const part = (step + 1) / SWEEP;
      return [right * part, down * part];
    });
  }
  if (grow <= 0) return [[right, down]];
  const around = (count: number, radius: number) =>
    Array.from({ length: count }, (_, step): [number, number] => {
      const angle = (2 * Math.PI * step) / count;
      return [right + radius * Math.cos(angle), down + radius * Math.sin(angle)];
    });
  return [...around(RING, grow), ...around(RING / 2, grow / 2)];
}

export interface TextLine {
  text: string;
  width: number;
  left: number;
  top: number;
}

export function layOutText(
  content: string,
  align: ClipTextAlign,
  vertical: ClipTextVertical,
  width: number,
  height: number,
  advance: (character: string) => number,
): TextLine[] {
  const lines = [{ text: "", width: 0 }];
  for (const character of content.trim()) {
    if (character === "\n") {
      lines.push({ text: "", width: 0 });
      continue;
    }
    const step = advance(character);
    let line = lines[lines.length - 1];
    if (line.width > 0 && line.width + step > width) {
      line = { text: "", width: 0 };
      lines.push(line);
    }
    line.text += character;
    line.width += step;
  }

  const shown = lines.slice(0, Math.max(1, Math.floor(height)));
  const spare = Math.max(0, height - shown.length);
  const top = vertical === "top" ? 0 : vertical === "bottom" ? spare : spare / 2;
  return shown.map((line, row) => {
    const free = Math.max(0, width - line.width);
    return { ...line, left: align === "left" ? 0 : align === "right" ? free : free / 2, top: top + row };
  });
}
