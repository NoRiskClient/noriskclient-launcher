const MAX_ZOOM = 4;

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


const SNAP_BACK_BELOW = 1.15;

export const settleScale = (scale: number) => (scale < SNAP_BACK_BELOW ? 1 : scale);
