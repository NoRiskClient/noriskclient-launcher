import type { ClipEffect, ClipEffectKind } from "../../../services/clip-service";
import { smooth, type Visible } from "./joins.ts";
import type { ZoomWindow } from "./zooms.ts";

export const STRENGTH = { min: 0.1, max: 1, step: 0.05 };

export const EFFECTS: { kind: ClipEffectKind; icon: string; label: string; strength: number; seconds: number }[] = [
  { kind: "shake", icon: "solar:smartphone-vibration-bold", label: "clips.editor.look.shake", strength: 0.5, seconds: 1 },
  { kind: "flash", icon: "solar:bolt-bold", label: "clips.editor.look.flash", strength: 0.8, seconds: 0.5 },
  { kind: "mono", icon: "solar:moon-bold", label: "clips.editor.look.mono", strength: 1, seconds: 3 },
  { kind: "vivid", icon: "solar:palette-bold", label: "clips.editor.look.vivid", strength: 0.5, seconds: 3 },
  { kind: "warm", icon: "solar:sun-bold", label: "clips.editor.look.warm", strength: 0.5, seconds: 3 },
  { kind: "cold", icon: "solar:snowflake-bold", label: "clips.editor.look.cold", strength: 0.5, seconds: 3 },
  { kind: "vignette", icon: "solar:mirror-bold", label: "clips.editor.look.vignette", strength: 0.6, seconds: 3 },
  { kind: "glitch", icon: "solar:tv-bold", label: "clips.editor.look.glitch", strength: 0.6, seconds: 1 },
  { kind: "film", icon: "solar:reel-bold", label: "clips.editor.look.film", strength: 0.7, seconds: 3 },
];

export function effectInfo(kind: ClipEffectKind) {
  return EFFECTS.find((effect) => effect.kind === kind) ?? EFFECTS[0];
}

export const EASE_SECONDS = 0.2;
const SHAKE_REACH = 0.035;
const FILM_STEPS = 12;
const GLITCH_STEPS = 10;

export const GRAIN_SIDE = 128;
export const GRAIN_CELL = 3;

export function chance(step: number, salt: number): number {
  let mixed = (Math.imul(step, 374761393) + Math.imul(salt, 668265263)) | 0;
  mixed = Math.imul(mixed ^ (mixed >>> 13), 1274126177);
  return ((mixed ^ (mixed >>> 16)) >>> 0) / 4294967296;
}

function stepAt(seconds: number, rate: number): number {
  return Math.floor(Math.max(0, seconds) * rate + 1e-6);
}

export function levelOf(effect: ClipEffect, seconds: number): number {
  const { startSeconds, endSeconds, strength } = effect;
  if (!(seconds >= startSeconds && seconds < endSeconds)) return 0;
  const length = endSeconds - startSeconds;
  if (effect.kind === "flash") return strength * (1 - (seconds - startSeconds) / length) ** 2;
  const ease = Math.min(EASE_SECONDS, length / 2);
  return strength * smooth(Math.min(seconds - startSeconds, endSeconds - seconds) / ease);
}

export function clearestMoment(effect: ClipEffect, seconds: number): number {
  if (levelOf(effect, seconds) >= effect.strength * 0.95) return seconds;
  if (effect.kind === "flash") return effect.startSeconds;
  return effect.startSeconds + Math.min(EASE_SECONDS, (effect.endSeconds - effect.startSeconds) / 2);
}

export function strongest(effects: ClipEffect[], kind: ClipEffectKind, seconds: number): number {
  return effects.reduce(
    (most, effect) => (effect.kind === kind ? Math.max(most, levelOf(effect, seconds)) : most),
    0,
  );
}

export const TINTS = ["#ff8c28", "#2878ff", "#be8c46", "#000000"];

export interface Tone {
  filter: string;
  tints: number[];
}

export function toneAt(effects: ClipEffect[], seconds: number): Tone {
  const level = (kind: ClipEffectKind) => strongest(effects, kind, seconds);
  const [mono, vivid, warm, cold, film] = [level("mono"), level("vivid"), level("warm"), level("cold"), level("film")];
  const colour = (1 - mono) * (1 + 0.9 * vivid) * (1 - 0.8 * film);
  const contrast = (1 + 0.18 * vivid) * (1 + 0.1 * warm) * (1 + 0.1 * cold) * (1 + 0.1 * film);
  const flicker = film > 0 ? chance(stepAt(seconds, FILM_STEPS), 5) : 0;
  return {
    filter:
      colour === 1 && contrast === 1 ? "" : `saturate(${colour.toFixed(4)}) contrast(${contrast.toFixed(4)})`,
    tints: [0.24 * warm, 0.24 * cold, 0.28 * film, 0.14 * film * flicker],
  };
}

export function shakeAt(effects: ClipEffect[], seconds: number): ZoomWindow | null {
  const level = strongest(effects, "shake", seconds);
  if (level <= 0) return null;
  const reach = SHAKE_REACH * level;
  const wave = (speed: number, start: number) => Math.sin(2 * Math.PI * speed * seconds + start);
  return {
    left: reach * (1 + 0.6 * wave(7.3, 0) + 0.4 * wave(11.7, 1.3)),
    top: reach * (1 + 0.6 * wave(8.9, 2.1) + 0.4 * wave(12.7, 0.4)),
    size: 1 - 2 * reach,
  };
}

export function windowWithin(inner: ZoomWindow | null, outer: ZoomWindow): ZoomWindow {
  if (!inner) return outer;
  return {
    left: outer.left + outer.size * inner.left,
    top: outer.top + outer.size * inner.top,
    size: outer.size * inner.size,
  };
}

export interface Tear {
  split: number;
  bands: { top: number; height: number; shift: number }[];
}

export function tearAt(effects: ClipEffect[], seconds: number): Tear | null {
  const level = strongest(effects, "glitch", seconds);
  if (level <= 0) return null;
  const step = stepAt(seconds, GLITCH_STEPS);
  const quiet = chance(step, 9) < 0.3;
  const size = 0.012 * level * (quiet ? 0.3 : 0.4 + 0.6 * chance(step, 1));
  return {
    split: chance(step, 2) < 0.5 ? -size : size,
    bands: Array.from({ length: quiet ? 0 : 4 }, (_, band) => ({
      top: 0.9 * chance(step, 10 + band * 3),
      height: 0.02 + 0.08 * chance(step, 11 + band * 3),
      shift: 0.16 * level * (chance(step, 12 + band * 3) - 0.5),
    })),
  };
}

export interface Age {
  grain: number;
  across: number;
  down: number;
  scratch: number | null;
  scratched: number;
}

export function ageAt(effects: ClipEffect[], seconds: number): Age | null {
  const level = strongest(effects, "film", seconds);
  if (level <= 0) return null;
  const step = stepAt(seconds, FILM_STEPS);
  const start = (salt: number) => Math.floor(chance(step, salt) * GRAIN_SIDE);
  return {
    grain: 0.22 * level,
    across: start(1),
    down: start(2),
    scratch: chance(step, 3) < 0.35 ? chance(step, 4) : null,
    scratched: 0.35 * level,
  };
}

export function grainAt(cell: number): number {
  return Math.floor(chance(cell, 77) * 255 - 127);
}

export function shownPart(window: ZoomWindow, visible: Visible): Visible {
  return {
    left: window.left + window.size * visible.left,
    top: window.top + window.size * visible.top,
    width: window.size * visible.width,
    height: window.size * visible.height,
  };
}

export function vignette(peak: number): string {
  return `radial-gradient(ellipse farthest-corner at center, rgba(0, 0, 0, 0) 45%, rgba(0, 0, 0, ${(0.85 * peak).toFixed(4)}) 100%)`;
}
