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
