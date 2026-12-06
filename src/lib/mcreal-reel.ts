const SCALE_DROP = 0.08;
const LIFT = 0.1;
const VEIL = 0.55;
const BEHIND = 2;
const AHEAD = 3;
const LOAD_AHEAD = 3;
const SPARK_NEAR = 0.72;
export const DOUBLE_TAP_MS = 320;
const DOUBLE_TAP_SLOP_PX = 56;

const clamp = (value: number, min: number, max: number) => Math.min(max, Math.max(min, value));

export function nearestSlide(scrollTop: number, height: number, count: number): number {
  if (height <= 0 || count <= 0) return 0;
  return clamp(Math.round(scrollTop / height), 0, count - 1);
}

export interface StackLook {
  scale: number;
  lift: number;
  veil: number;
}

export function stackLook(depth: number, reducedMotion: boolean): StackLook {
  const covered = clamp(-depth, 0, 1);
  if (covered === 0) return { scale: 1, lift: 0, veil: 0 };
  const veil = VEIL * covered;
  if (reducedMotion) return { scale: 1, lift: 0, veil };
  return { scale: 1 - SCALE_DROP * covered, lift: -LIFT * covered, veil };
}

export const isNearSlide = (slide: number, current: number) => slide >= current - BEHIND && slide <= current + AHEAD;

export const shouldLoadMore = ({ index, count, hasMore, loading }: { index: number; count: number; hasMore: boolean; loading: boolean }) =>
  hasMore && !loading && index >= count - LOAD_AHEAD;

export function createTapTracker(windowMs: number, slopPx: number) {
  let last: { at: number; x: number; y: number } | null = null;
  return {
    tap(at: number, x: number, y: number): "single" | "double" {
      const isDouble = !!last && at - last.at <= windowMs && Math.hypot(x - last.x, y - last.y) <= slopPx;
      last = isDouble ? null : { at, x, y };
      return isDouble ? "double" : "single";
    },
  };
}

export const createDoubleTapTracker = () => createTapTracker(DOUBLE_TAP_MS, DOUBLE_TAP_SLOP_PX);

export function heartSparks(count: number, reach: number): { dx: number; dy: number }[] {
  return Array.from({ length: count }, (_, index) => {
    const angle = (index / count) * 2 * Math.PI + 0.39;
    const distance = reach * (index % 2 === 0 ? 1 : SPARK_NEAR);
    return { dx: Math.cos(angle) * distance, dy: Math.sin(angle) * distance };
  });
}

export function slidesInMotion(scrollTop: number, height: number, count: number): { from: number; to: number } {
  if (height <= 0 || count <= 0) return { from: 0, to: -1 };
  const position = scrollTop / height;
  return {
    from: clamp(Math.floor(position) - 1, 0, count - 1),
    to: clamp(Math.ceil(position) + 1, 0, count - 1),
  };
}
