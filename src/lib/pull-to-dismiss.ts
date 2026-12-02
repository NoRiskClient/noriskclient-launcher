const DISMISS_DISTANCE = 0.22;
const DISMISS_FLICK = 0.6;
const FADE_DISTANCE = 0.5;
const SHRINK = 0.15;

const clamp = (value: number, min: number, max: number) => Math.min(max, Math.max(min, value));

export function dismissLook(pull: number, height: number): { backdrop: number; scale: number } {
  const progress = height > 0 ? clamp(pull / (height * FADE_DISTANCE), 0, 1) : 0;
  return { backdrop: 1 - progress, scale: 1 - SHRINK * progress };
}

export const shouldDismiss = (pull: number, velocity: number, height: number) =>
  pull > 0 && (pull > height * DISMISS_DISTANCE || velocity > DISMISS_FLICK);
