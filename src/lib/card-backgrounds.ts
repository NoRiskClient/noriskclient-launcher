import type { CSSProperties } from "react";
import { BLOCK_ICONS } from "../data/block-icons";
import type { CardBackground } from "../types/profile";

export const CARD_PATTERNS: ((accent: string) => CSSProperties)[] = [
  (accent) => ({
    background: `radial-gradient(60% 120% at 100% 0%, ${accent}55, transparent 70%), radial-gradient(50% 90% at 0% 100%, ${accent}22, transparent 70%)`,
  }),
  (accent) => ({
    background: `linear-gradient(120deg, transparent 35%, ${accent}33 50%, transparent 65%), linear-gradient(120deg, transparent 55%, ${accent}22 68%, transparent 80%)`,
  }),
  (accent) => ({
    backgroundImage: `radial-gradient(circle at 1px 1px, ${accent}55 1px, transparent 0), radial-gradient(70% 120% at 100% 0%, ${accent}40, transparent 70%)`,
    backgroundSize: "14px 14px, 100% 100%",
    maskImage: "linear-gradient(to left, black, transparent 80%)",
  }),
  (accent) => ({
    background: `repeating-radial-gradient(circle at 100% 0%, ${accent}26 0 1px, transparent 1px 16px), radial-gradient(80% 140% at 100% 0%, ${accent}40, transparent 70%)`,
  }),
  (accent) => ({
    backgroundImage: `linear-gradient(${accent}22 1px, transparent 1px), linear-gradient(90deg, ${accent}22 1px, transparent 1px), radial-gradient(70% 120% at 100% 0%, ${accent}40, transparent 70%)`,
    backgroundSize: "20px 20px, 20px 20px, 100% 100%",
    maskImage: "linear-gradient(to left, black, transparent 85%)",
  }),
  (accent) => ({
    background: `repeating-linear-gradient(135deg, ${accent}1f 0 2px, transparent 2px 12px)`,
    maskImage: "linear-gradient(to left, black, transparent 75%)",
  }),
  (accent) => ({
    backgroundImage: `linear-gradient(45deg, ${accent}26 25%, transparent 25%, transparent 75%, ${accent}26 75%), linear-gradient(45deg, ${accent}26 25%, transparent 25%, transparent 75%, ${accent}26 75%)`,
    backgroundSize: "16px 16px",
    backgroundPosition: "0 0, 8px 8px",
    maskImage: "radial-gradient(80% 140% at 100% 0%, black, transparent 75%)",
  }),
  (accent) => ({
    background: `radial-gradient(120% 60% at 50% 120%, ${accent}66, transparent 70%)`,
  }),
  (accent) => ({
    backgroundImage: `linear-gradient(45deg, ${accent}2e 1px, transparent 1px), linear-gradient(-45deg, ${accent}2e 1px, transparent 1px)`,
    backgroundSize: "18px 18px",
    maskImage: "linear-gradient(to left, black, transparent 80%)",
  }),
  (accent) => ({
    background: `linear-gradient(135deg, ${accent}4d, transparent 55%), linear-gradient(315deg, ${accent}26, transparent 45%)`,
  }),
];

export function autoPattern(profileId: string): number {
  const seed = [...profileId].reduce((acc, ch) => (Math.imul(acc, 31) + ch.charCodeAt(0)) | 0, 7) >>> 0;
  return seed % CARD_PATTERNS.length;
}

export function patternStyle(id: number, accent: string): CSSProperties {
  return CARD_PATTERNS[((id % CARD_PATTERNS.length) + CARD_PATTERNS.length) % CARD_PATTERNS.length](accent);
}

export function blockUrl(id: string): string | null {
  return BLOCK_ICONS.find((block) => block.id === id)?.url ?? null;
}

export function sameBackground(a: CardBackground | null, b: CardBackground | null): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}
