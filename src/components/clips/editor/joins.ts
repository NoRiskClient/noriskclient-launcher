import type { ClipRemoved, ClipSpeed, ClipTransition, ClipTransitionKind, Span } from "../../../services/clip-service";
import { merged, type TimeView } from "./shared.ts";
import { rateAt, rateSteps } from "./speeds.ts";
import type { FadeStep } from "./fades.ts";
import type { ZoomWindow } from "./zooms.ts";

export const TRANSITION_SECONDS = { min: 0.2, max: 2, step: 0.1 };

export const NEW_TRANSITION: ClipTransition = { kind: "crossfade", seconds: 0.6 };

export const TRANSITIONS: { kind: ClipTransitionKind | null; icon: string; label: string }[] = [
  { kind: null, icon: "solar:scissors-square-bold", label: "clips.editor.join.none" },
  { kind: "crossfade", icon: "solar:layers-bold", label: "clips.editor.join.crossfade" },
  { kind: "black", icon: "solar:moon-bold", label: "clips.editor.join.black" },
  { kind: "flash", icon: "solar:bolt-bold", label: "clips.editor.join.flash" },
  { kind: "slide", icon: "solar:square-forward-bold", label: "clips.editor.join.slide" },
  { kind: "zoom", icon: "solar:maximize-square-bold", label: "clips.editor.join.zoom" },
];

const SHORTEST_HALF = 0.05;
const RUSH = 1.5;
const EDGE = 0.0001;
const SOUND_STEPS = 12;

export type Side = "before" | "after";

export interface Join {
  kind: ClipTransitionKind;
  from: number;
  to: number;
  shown: number;
  half: number;
  rateBefore: number;
  rateAfter: number;
  opens: number;
  closes: number;
}

export function needsBoth(kind: ClipTransitionKind): boolean {
  return kind === "crossfade" || kind === "slide" || kind === "zoom";
}

export function mergedCuts(cuts: ClipRemoved[]): ClipRemoved[] {
  return merged(cuts).map((cut) => {
    if (cut.transition) return cut;
    const inside = cuts.find(
      (old) => old.transition && old.startSeconds >= cut.startSeconds && old.endSeconds <= cut.endSeconds,
    );
    return inside ? { ...cut, transition: inside.transition } : cut;
  });
}

function roomAt(
  cuts: Span[],
  index: number,
  view: TimeView,
  speeds: ClipSpeed[],
  start: number,
  end: number,
): { either: number; both: number; rateBefore: number; rateAfter: number } | null {
  const { startSeconds: from, endSeconds: to } = cuts[index];
  if (from <= start || to >= end) return null;
  const opened = Math.max(start, cuts[index - 1]?.endSeconds ?? start);
  const closed = Math.min(end, cuts[index + 1]?.startSeconds ?? end);
  const shown = view.toView(to);
  const either = Math.min(shown - view.toView(opened), view.toView(closed) - shown) / 2;
  const rateBefore = rateAt(speeds, from - EDGE);
  const rateAfter = rateAt(speeds, to);
  return { either, both: Math.min(either, (to - from) / Math.max(rateBefore, rateAfter)), rateBefore, rateAfter };
}

export function longestTransition(
  cuts: Span[],
  index: number,
  kind: ClipTransitionKind,
  view: TimeView,
  speeds: ClipSpeed[],
  start: number,
  end: number,
): number {
  const room = roomAt(cuts, index, view, speeds, start, end);
  if (!room) return 0;
  const half = needsBoth(kind) ? room.both : room.either;
  return half < SHORTEST_HALF ? 0 : Math.min(TRANSITION_SECONDS.max, half * 2);
}

export interface SpreadTransition {
  cuts: ClipRemoved[];
  changed: number;
  skipped: number;
}

export function spreadTransition(
  cuts: ClipRemoved[],
  transition: ClipTransition | null,
  view: TimeView,
  speeds: ClipSpeed[],
  start: number,
  end: number,
): SpreadTransition {
  let [changed, skipped] = [0, 0];
  const next = cuts.map((cut, index): ClipRemoved => {
    const { startSeconds, endSeconds, transition: old } = cut;
    if (startSeconds <= start || endSeconds >= end) return cut;
    if (old?.kind === transition?.kind && old?.seconds === transition?.seconds) return cut;
    if (transition && longestTransition(cuts, index, transition.kind, view, speeds, start, end) === 0) {
      skipped += 1;
      return cut;
    }
    changed += 1;
    return transition ? { startSeconds, endSeconds, transition: { ...transition } } : { startSeconds, endSeconds };
  });
  return { cuts: next, changed, skipped };
}

export function findJoins(
  cuts: ClipRemoved[],
  view: TimeView,
  speeds: ClipSpeed[],
  start: number,
  end: number,
  shot: { from: number; to: number },
): Join[] {
  return cuts.flatMap((cut, index): Join[] => {
    const { transition, startSeconds: from, endSeconds: to } = cut;
    const room = transition ? roomAt(cuts, index, view, speeds, start, end) : null;
    if (!transition || !room || from <= shot.from || to >= shot.to) return [];
    const longest = longestTransition(cuts, index, transition.kind, view, speeds, start, end);
    const half = Math.min(transition.seconds, longest) / 2;
    if (half < SHORTEST_HALF) return [];
    const shown = view.toView(to);
    return [
      {
        kind: transition.kind,
        from,
        to,
        shown,
        half,
        rateBefore: room.rateBefore,
        rateAfter: room.rateAfter,
        opens: view.fromView(shown - half),
        closes: view.fromView(shown + half),
      },
    ];
  });
}

export interface Meeting {
  join: Join;
  side: Side;
  along: number;
}

export function meetingAt(joins: Join[], view: TimeView, seconds: number): Meeting | null {
  for (const join of joins) {
    const side = seconds < join.from ? "before" : "after";
    if (side === "before" ? seconds < join.opens : seconds < join.to || seconds >= join.closes) continue;
    return { join, side, along: (view.toView(seconds) - join.shown) / join.half };
  }
  return null;
}

export function partnerTime({ join, side, along }: Meeting): number {
  return side === "before"
    ? join.to + along * join.half * join.rateAfter
    : join.from + along * join.half * join.rateBefore;
}

export function partnerRate({ join, side }: Meeting): number {
  return side === "before" ? join.rateAfter : join.rateBefore;
}

export function leadStart(join: Join): number {
  return join.to - join.half * join.rateAfter;
}

export function edgeOf(join: Join, side: Side): number {
  return side === "before" ? join.from - EDGE : join.to;
}

export function smooth(along: number): number {
  const inside = Math.max(0, Math.min(1, along));
  return inside * inside * (3 - 2 * inside);
}

export function joinLoudness(kind: ClipTransitionKind, side: Side, along: number): number {
  const inside = Math.max(-1, Math.min(1, along));
  if (kind === "flash") return 1;
  if (kind === "black") return Math.max(0, side === "before" ? -inside : inside);
  const turn = ((inside + 1) * Math.PI) / 4;
  return side === "before" ? Math.cos(turn) : Math.sin(turn);
}

export interface SideLook {
  opacity: number;
  shift: number;
  inset: [right: number, left: number];
  window: ZoomWindow | null;
}

export const STILL: SideLook = { opacity: 1, shift: 0, inset: [0, 0], window: null };

export interface Visible {
  left: number;
  top: number;
  width: number;
  height: number;
}

export function sideLook({ join, along }: Meeting, side: Side, visible: Visible): SideLook {
  const share = (along + 1) / 2;
  if (join.kind === "crossfade") return { ...STILL, opacity: side === "after" ? share : 1 - share };
  if (join.kind === "slide") {
    const moved = smooth(share) * visible.width;
    return side === "before"
      ? { ...STILL, shift: -moved, inset: [1 - visible.left - visible.width, 0] }
      : { ...STILL, shift: visible.width - moved, inset: [0, visible.left] };
  }
  if (join.kind !== "zoom") return STILL;
  const near = side === "before" ? share : 1 - share;
  const size = 1 / (1 + RUSH * near * near);
  const top = smooth(along + 0.5);
  return {
    ...STILL,
    opacity: side === "after" ? top : 1 - top,
    window: {
      left: (visible.left + visible.width / 2) * (1 - size),
      top: (visible.top + visible.height / 2) * (1 - size),
      size,
    },
  };
}

export function joinCover(meeting: Meeting | null): { colour: string; opacity: number } | null {
  if (!meeting || needsBoth(meeting.join.kind)) return null;
  const near = 1 - Math.abs(meeting.along);
  return meeting.join.kind === "black" ? { colour: "#000", opacity: near } : { colour: "#fff", opacity: near * near };
}

export interface Voice {
  from: number;
  until: number | null;
  edge: number | null;
  delay: (seconds: number) => number;
  rates: [delay: number, rate: number][];
  loud: FadeStep[];
}

function loudSteps(join: Join, side: Side, along: number): FadeStep[] {
  const first = Math.max(along, -1);
  const steps: FadeStep[] = along < -1 ? [[0, joinLoudness(join.kind, side, -1)]] : [];
  for (let step = 0; step <= SOUND_STEPS; step++) {
    const at = first + ((1 - first) * step) / SOUND_STEPS;
    steps.push([(at - along) * join.half, joinLoudness(join.kind, side, at)]);
  }
  return steps;
}

export function voicesAt(joins: Join[], view: TimeView, speeds: ClipSpeed[], pace: TimeView, at: number): Voice[] {
  const main: Voice = {
    from: at,
    until: null,
    edge: null,
    delay: (seconds) => pace.toView(seconds) - pace.toView(at),
    rates: rateSteps(speeds, pace, at),
    loud: [],
  };
  const join = joins.find((one) => at < one.from || (at >= one.to && at < one.closes));
  if (!join) return [main];
  const side: Side = at < join.from ? "before" : "after";
  const along = (view.toView(at) - join.shown) / join.half;
  main.loud = loudSteps(join, side, along);
  if (!needsBoth(join.kind)) return [main];

  if (side === "after") {
    const from = join.from + along * join.half * join.rateBefore;
    return [
      main,
      {
        from,
        until: join.from + join.half * join.rateBefore,
        edge: edgeOf(join, "before"),
        delay: (seconds) => (seconds - from) / join.rateBefore,
        rates: [[0, join.rateBefore]],
        loud: loudSteps(join, "before", along),
      },
    ];
  }
  const wait = Math.max(0, (-1 - along) * join.half);
  const from = join.to + Math.max(along, -1) * join.half * join.rateAfter;
  const meets = -along * join.half;
  return [
    main,
    {
      from,
      until: null,
      edge: join.to,
      delay: (seconds) =>
        seconds < join.to
          ? wait + (seconds - from) / join.rateAfter
          : meets + pace.toView(seconds) - pace.toView(join.to),
      rates: [
        [wait, join.rateAfter],
        ...rateSteps(speeds, pace, join.to).map(([delay, rate]): [number, number] => [meets + delay, rate]),
      ],
      loud: loudSteps(join, "after", along),
    },
  ];
}
