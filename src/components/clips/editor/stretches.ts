import type { Span } from "../../../services/clip-service";
import { MIN_LENGTH, clamp, tidy, type TimeView } from "./shared.ts";

export type BarEdge = "move" | "start" | "end";

const NEW_SECONDS = 3;

export function ordered<T extends Span>(spans: T[]): T[] {
  return [...spans].sort((a, b) => a.startSeconds - b.startSeconds);
}

export function freeStretch(spans: Span[], view: TimeView, at: number, start: number, end: number, seconds = NEW_SECONDS): Span | null {
  const first = view.toView(start);
  const last = view.toView(end);
  const from = clamp(view.toView(at), first, last - MIN_LENGTH);
  let low = first;
  let high = last;
  for (const span of spans) {
    const [spanFrom, spanTo] = [view.toView(span.startSeconds), view.toView(span.endSeconds)];
    if (spanTo <= from) low = Math.max(low, spanTo);
    else if (spanFrom >= from) high = Math.min(high, spanFrom);
    else return null;
  }
  if (high - low < MIN_LENGTH) return null;
  const length = Math.min(seconds, high - low);
  const begin = clamp(from, low, high - length);
  return { startSeconds: tidy(view.fromView(begin)), endSeconds: tidy(Math.min(end, view.fromView(begin + length))) };
}

export function movedStretch(
  spans: Span[],
  index: number,
  origin: Span,
  edge: BarEdge,
  by: number,
  view: TimeView,
  pull: (edges: number[]) => number = () => 0,
): Span {
  const from = view.toView(origin.startSeconds);
  const to = view.toView(origin.endSeconds);
  const low = index > 0 ? view.toView(spans[index - 1].endSeconds) : 0;
  const high = index < spans.length - 1 ? view.toView(spans[index + 1].startSeconds) : view.length;
  if (edge === "move") {
    const begin = clamp(from + by + pull([from + by, to + by]), low, high - (to - from));
    return { startSeconds: tidy(view.fromView(begin)), endSeconds: tidy(view.fromView(begin + to - from)) };
  }
  if (edge === "start") {
    const begin = clamp(from + by + pull([from + by]), low, to - MIN_LENGTH);
    return { startSeconds: tidy(view.fromView(begin)), endSeconds: origin.endSeconds };
  }
  const finish = clamp(to + by + pull([to + by]), from + MIN_LENGTH, high);
  return { startSeconds: origin.startSeconds, endSeconds: tidy(view.fromView(finish)) };
}
