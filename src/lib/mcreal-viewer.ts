const MAX_ZOOM = 4;
const DISMISS_DISTANCE = 0.22;
const DISMISS_FLICK = 0.6;
const FADE_DISTANCE = 0.5;
const SHRINK = 0.15;

interface Point {
  x: number;
  y: number;
}

interface Size {
  width: number;
  height: number;
}

const clamp = (value: number, min: number, max: number) => Math.min(max, Math.max(min, value));

export const pinchScale = (startScale: number, startDistance: number, distance: number) =>
  clamp(startDistance > 0 ? (startScale * distance) / startDistance : startScale, 1, MAX_ZOOM);

export function clampPan(pan: Point, scale: number, box: Size): Point {
  const maxX = ((scale - 1) * box.width) / 2;
  const maxY = ((scale - 1) * box.height) / 2;
  return { x: clamp(pan.x, -maxX, maxX) + 0, y: clamp(pan.y, -maxY, maxY) + 0 };
}

export function dismissLook(pull: number, height: number): { backdrop: number; scale: number } {
  const progress = height > 0 ? clamp(pull / (height * FADE_DISTANCE), 0, 1) : 0;
  return { backdrop: 1 - progress, scale: 1 - SHRINK * progress };
}

export const shouldDismiss = (pull: number, velocity: number, height: number) =>
  pull > 0 && (pull > height * DISMISS_DISTANCE || velocity > DISMISS_FLICK);

const SNAP_BACK_BELOW = 1.15;

export const settleScale = (scale: number) => (scale < SNAP_BACK_BELOW ? 1 : scale);
