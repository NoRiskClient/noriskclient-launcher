import type { ClipMotion } from "../../../services/clip-service";

export const STICKERS = [
  "heart",
  "star",
  "crown",
  "trophy",
  "fire",
  "bolt",
  "boom",
  "skull",
  "eyes",
  "laugh",
  "shock",
  "cool",
] as const;

const FIRST_HEIGHT = 0.35;
const WIDEST = 0.6;

export function stickerBox(size: [number, number] | undefined, ratio: number): { width: number; height: number } {
  const [across, down] = size ?? [1, 1];
  const shape = across > 0 && down > 0 && ratio > 0 ? across / down / ratio : 1 / ratio;
  const width = Math.min(FIRST_HEIGHT * shape, WIDEST);
  return { width, height: width / shape };
}

export function motionFrame(motion: ClipMotion, seconds: number): number {
  const length = motion.delays.reduce((sum, delay) => sum + delay, 0);
  if (length <= 0) return 0;
  let left = Math.round(Math.max(0, seconds) * 1000) % length;
  for (const [frame, delay] of motion.delays.entries()) {
    if (left < delay) return frame;
    left -= delay;
  }
  return 0;
}

export function motionCell(motion: ClipMotion, frame: number): [number, number] {
  return [(frame % motion.columns) * motion.width, Math.floor(frame / motion.columns) * motion.height];
}
