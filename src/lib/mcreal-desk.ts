export const DESK = {
  ASPECT: 16 / 9,
  PEEK: 0.16,
  GAP: 0.025,
  SCALE_DROP: 0.08,
  RECEDE: 0.1,
  VEIL: 0.55,
  PEEK_VEIL: 0.4,
  WHEEL_QUIET_MS: 160,
  EDGE_BOUNCE: 0.06,
  KICK_RETURN_MS: 560,
  DRAG_THRESHOLD: 6,
  DRAG_RESISTANCE: 0.35,
  MAX_OVERSCROLL: 0.4,
  COMMIT_FRACTION: 0.2,
  PROJECTION_SECONDS: 0.12,
  MIN_FLICK: 0.25,
  VELOCITY_WINDOW_MS: 90,
  RESPONSE_MS: 400,
  MAX_FRAME_MS: 64,
  MAX_STEP_MS: 20,
  DAMPING: 0.9,
  REST: 0.0005,
} as const;

export interface ReelFit {
  width: number;
  slide: number;
  height: number;
}

export function fitReel(width: number, height: number): ReelFit {
  const fitted = Math.max(0, Math.min(width, (height * DESK.ASPECT) / (1 + DESK.PEEK)));
  const slide = fitted / DESK.ASPECT;
  return { width: fitted, slide, height: slide * (1 + DESK.PEEK) };
}

export interface SlideLook {
  y: number;
  scale: number;
  veil: number;
}

export function slideLook(depth: number, slide: number): SlideLook {
  if (depth >= 0) return { y: depth * slide * (1 + DESK.GAP), scale: 1, veil: DESK.PEEK_VEIL * Math.min(1, depth) };
  const travel = Math.min(1, -depth);
  return { y: -DESK.RECEDE * travel * slide, scale: 1 - DESK.SCALE_DROP * travel, veil: DESK.VEIL * travel };
}

export function resist(raw: number, last: number): number {
  if (raw < 0) return Math.max(-DESK.MAX_OVERSCROLL, raw * DESK.DRAG_RESISTANCE);
  if (raw > last) return Math.min(last + DESK.MAX_OVERSCROLL, last + (raw - last) * DESK.DRAG_RESISTANCE);
  return raw;
}

export function releaseTarget(origin: number, position: number, velocity: number, last: number): number {
  const flick = Math.abs(velocity) < DESK.MIN_FLICK ? 0 : velocity;
  const projected = position + flick * DESK.PROJECTION_SECONDS - origin;
  const step = projected > DESK.COMMIT_FRACTION ? 1 : projected < -DESK.COMMIT_FRACTION ? -1 : 0;
  return Math.min(Math.max(origin + step, 0), Math.max(last, 0));
}

export interface SpringState {
  position: number;
  velocity: number;
}

export function springStep(state: SpringState, target: number, dtMs: number): SpringState & { resting: boolean } {
  const omega = (2 * Math.PI) / (DESK.RESPONSE_MS / 1000);
  const frameMs = Math.min(dtMs, DESK.MAX_FRAME_MS);
  const steps = Math.ceil(frameMs / DESK.MAX_STEP_MS);
  const dt = frameMs / steps / 1000;
  let { position, velocity } = state;
  for (let step = 0; step < steps; step += 1) {
    const acceleration = -omega * omega * (position - target) - 2 * DESK.DAMPING * omega * velocity;
    velocity += acceleration * dt;
    position += velocity * dt;
  }
  const resting = Math.abs(position - target) < DESK.REST && Math.abs(velocity) < DESK.REST * 10;
  return resting ? { position: target, velocity: 0, resting } : { position, velocity, resting };
}

export const isFreshWheel = (now: number, lastWheel: number) => now - lastWheel >= DESK.WHEEL_QUIET_MS;
