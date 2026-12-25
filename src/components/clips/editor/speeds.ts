import type { ClipSpeed } from "../../../services/clip-service";
import type { TimeView } from "./shared.ts";
import type { BarEdge } from "./stretches.ts";

export const SPEED_RATES = [0.25, 0.5, 0.75, 1.5, 2];

export const NEW_SPEED = { rate: 0.5 };

export function rateAt(speeds: ClipSpeed[], seconds: number): number {
  return speeds.find((speed) => seconds >= speed.startSeconds && seconds < speed.endSeconds)?.rate ?? 1;
}

export function rateSteps(speeds: ClipSpeed[], pace: TimeView, at: number): [delay: number, rate: number][] {
  const turns = speeds.flatMap((speed) => [speed.startSeconds, speed.endSeconds]).filter((turn) => turn > at);
  return [at, ...turns].map((turn) => [pace.toView(turn) - pace.toView(at), rateAt(speeds, turn)]);
}

export function draggedBy(speed: ClipSpeed, edge: BarEdge, by: number, view: TimeView): number {
  if (edge === "move" || view.length <= 0) return by;
  const longer = 1 / speed.rate - 1;
  if (edge === "start") {
    return by / (1 + ((view.toView(speed.startSeconds) + by) / view.length) * longer);
  }
  return by / (1 / speed.rate - ((view.toView(speed.endSeconds) + by) / view.length) * longer);
}
