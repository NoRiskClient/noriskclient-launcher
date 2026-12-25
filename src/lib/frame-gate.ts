const TOLERANCE_MS = 2;

export function createFrameGate(fps: number): (now: number) => boolean {
  const interval = 1000 / fps;
  let due = 0;
  return (now) => {
    if (now < due - TOLERANCE_MS) return false;
    due = (now - due < interval ? due : now) + interval;
    return true;
  };
}

const BACKGROUND_FPS = { low: 20, medium: 24, high: 30 };

export const createBackgroundFrameGate = (quality: keyof typeof BACKGROUND_FPS) =>
  createFrameGate(BACKGROUND_FPS[quality]);
