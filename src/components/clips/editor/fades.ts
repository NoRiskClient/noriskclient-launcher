export interface ClipFades {
  fadeIn: number;
  fadeOut: number;
}

export const NO_FADES: ClipFades = { fadeIn: 0, fadeOut: 0 };

export const LONGEST_FADE = 3;

export type FadeStep = [delay: number, level: number];

export function fittedFades({ fadeIn, fadeOut }: ClipFades, length: number): ClipFades {
  const both = fadeIn + fadeOut;
  if (both <= length || both <= 0) return { fadeIn, fadeOut };
  const shrink = Math.max(0, length) / both;
  return { fadeIn: fadeIn * shrink, fadeOut: fadeOut * shrink };
}

export function fadeLevel(fades: ClipFades, length: number, at: number): number {
  const { fadeIn, fadeOut } = fittedFades(fades, length);
  const part = (along: number, fade: number) => (fade > 0 ? Math.max(0, Math.min(1, along / fade)) : 1);
  return Math.min(part(at, fadeIn), part(length - at, fadeOut));
}

export function fadeSteps(fades: ClipFades, length: number, at: number): FadeStep[] {
  const { fadeIn, fadeOut } = fittedFades(fades, length);
  const turns = [fadeIn > 0 ? fadeIn : null, fadeOut > 0 ? length - fadeOut : null, fadeOut > 0 ? length : null];
  return [
    [0, fadeLevel(fades, length, at)],
    ...turns
      .filter((turn): turn is number => turn !== null && turn > at)
      .map((turn): FadeStep => [turn - at, fadeLevel(fades, length, turn)]),
  ];
}
