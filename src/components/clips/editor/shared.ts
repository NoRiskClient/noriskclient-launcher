import type {
  ClipCorner,
  ClipOverlay,
  ClipShape,
  ClipSpeed,
  ClipTextAlign,
  ClipTextVertical,
  Span,
} from "../../../services/clip-service";

export const MIN_LENGTH = 0.5;

export const NUDGE = 0.1;

export const MIN_BOX = 0.05;

const DEFAULT_BLUR = 12;

const TICK_STEPS: { step: number; minor: number }[] = [
  { step: 0.1, minor: 5 },
  { step: 0.2, minor: 4 },
  { step: 0.5, minor: 5 },
  { step: 1, minor: 4 },
  { step: 2, minor: 4 },
  { step: 5, minor: 5 },
  { step: 10, minor: 5 },
  { step: 15, minor: 3 },
  { step: 30, minor: 6 },
  { step: 60, minor: 4 },
  { step: 120, minor: 4 },
  { step: 300, minor: 5 },
];

const MAX_TICKS = 12;

interface Ruler {
  step: number;
  majors: number[];
  minors: number[];
}

export function rulerTicks(duration: number): Ruler {
  if (duration <= 0) return { step: 1, majors: [], minors: [] };
  const { step, minor } = TICK_STEPS.find((entry) => duration / entry.step <= MAX_TICKS) ?? {
    step: Math.ceil(duration / MAX_TICKS / 600) * 600,
    minor: 6,
  };
  const fine = step / minor;
  const majors: number[] = [];
  const minors: number[] = [];
  for (let index = 0; index * fine <= duration + 0.001; index++) {
    const at = Number((index * fine).toFixed(3));
    if (index % minor === 0) majors.push(at);
    else minors.push(at);
  }
  return { step, majors, minors };
}

export type NewOverlay =
  | { kind: "blur"; strength: number }
  | { kind: "box"; colour: number }
  | { kind: "arrow"; colour: number; thickness: number; towards: ClipCorner }
  | { kind: "text"; content: string; size: number; colour: number; align: ClipTextAlign; vertical: ClipTextVertical }
  | { kind: "sticker"; image: string };

export const TOOLS: { icon: string; label: string; seed: NewOverlay }[] = [
  {
    icon: "solar:magic-stick-bold",
    label: "clips.editor.tool.blur",
    seed: { kind: "blur", strength: DEFAULT_BLUR },
  },
  {
    icon: "solar:stop-bold",
    label: "clips.editor.tool.box",
    seed: { kind: "box", colour: 0xffffff },
  },
  {
    icon: "solar:arrow-right-up-bold",
    label: "clips.editor.tool.arrow",
    seed: { kind: "arrow", colour: 0xffffff, thickness: 6, towards: "bottom_right" },
  },
  {
    icon: "solar:text-bold",
    label: "clips.editor.tool.text",
    seed: { kind: "text", content: "", size: 48, colour: 0xffffff, align: "center", vertical: "center" },
  },
];

export const OVERLAY_NAME: Record<ClipOverlay["kind"], string> = {
  blur: "clips.editor.overlay.name",
  box: "clips.editor.overlay.name_box",
  arrow: "clips.editor.overlay.name_arrow",
  text: "clips.editor.overlay.name_text",
  sticker: "clips.editor.overlay.name_sticker",
};

export const OVERLAY_ICON: Record<ClipOverlay["kind"], string> = {
  blur: "solar:magic-stick-bold",
  box: "solar:stop-bold",
  arrow: "solar:arrow-right-up-bold",
  text: "solar:text-bold",
  sticker: "solar:sticker-smile-circle-bold",
};

export function toHex(colour: number): string {
  return `#${colour.toString(16).padStart(6, "0")}`;
}

export const SHAPES: { choice: ClipShape; ratio: number | null; label: string }[] = [
  { choice: "original", ratio: null, label: "clips.editor.shape.original" },
  { choice: "vertical", ratio: 9 / 16, label: "clips.editor.shape.vertical" },
  { choice: "square", ratio: 1, label: "clips.editor.shape.square" },
  { choice: "wide", ratio: 21 / 9, label: "clips.editor.shape.wide" },
];

export type Panel = "tools" | "effects" | "audio" | "format" | "export";

export const PANELS: { id: Panel; icon: string; label: string; hint: string }[] = [
  { id: "tools", icon: "solar:widget-bold", label: "clips.editor.tools", hint: "clips.editor.tools.hint" },
  { id: "effects", icon: "solar:stars-bold", label: "clips.editor.effects", hint: "clips.editor.effects.hint" },
  { id: "audio", icon: "solar:soundwave-bold", label: "clips.editor.audio", hint: "clips.editor.audio.hint" },
  { id: "format", icon: "solar:smartphone-bold", label: "clips.editor.shape.label", hint: "clips.editor.shape.hint" },
  { id: "export", icon: "solar:export-bold", label: "clips.editor.export.label", hint: "clips.editor.export.hint" },
];

export interface LaneWindow {
  start: number | null;
  end: number | null;
}

export const NO_WINDOW: LaneWindow = { start: null, end: null };

export type Translate = (key: string, options?: Record<string, unknown>) => string;

export function overlayTint(overlay: ClipOverlay, fallback: string): string {
  return "colour" in overlay ? toHex(overlay.colour) : fallback;
}

export function clamp(value: number, low: number, high: number): number {
  return Math.max(low, Math.min(value, Math.max(low, high)));
}

export function merged<T extends Span>(spans: T[]): T[] {
  const out: T[] = [];
  for (const span of [...spans].sort((a, b) => a.startSeconds - b.startSeconds)) {
    const last = out[out.length - 1];
    if (last && span.startSeconds <= last.endSeconds) {
      last.endSeconds = Math.max(last.endSeconds, span.endSeconds);
    } else {
      out.push({ ...span });
    }
  }
  return out;
}

export function hollowed(spans: Span[], from: number, to: number): number {
  return spans.reduce(
    (sum, span) =>
      sum + Math.max(0, Math.min(span.endSeconds, to) - Math.max(span.startSeconds, from)),
    0,
  );
}

export interface TimeView {
  whole: number;
  length: number;
  pieces: Span[];
  holes: Span[];
  toView: (seconds: number) => number;
  fromView: (seconds: number) => number;
  percent: (seconds: number) => number;
  shift: (seconds: number, by: number) => number;
}

function toView(holes: Span[], seconds: number): number {
  let out = seconds;
  for (const hole of holes) {
    if (seconds <= hole.startSeconds) break;
    out -= Math.min(seconds, hole.endSeconds) - hole.startSeconds;
  }
  return out;
}

function fromView(holes: Span[], seconds: number): number {
  let out = seconds;
  for (const hole of holes) {
    if (out < hole.startSeconds) break;
    out += hole.endSeconds - hole.startSeconds;
  }
  return out;
}

function keptPieces(holes: Span[], duration: number): Span[] {
  const out: Span[] = [];
  let at = 0;
  for (const hole of holes) {
    if (hole.startSeconds > at) out.push({ startSeconds: at, endSeconds: Math.min(hole.startSeconds, duration) });
    at = Math.max(at, hole.endSeconds);
  }
  if (duration > at) out.push({ startSeconds: at, endSeconds: duration });
  return out.filter((piece) => piece.endSeconds > piece.startSeconds);
}

interface Bend {
  from: number;
  to: number;
  rate: number;
}

function bendsOf(speeds: ClipSpeed[], holes: Span[]): Bend[] {
  return speeds
    .map(({ startSeconds, endSeconds, rate }) => ({
      from: toView(holes, startSeconds),
      to: toView(holes, endSeconds),
      rate,
    }))
    .filter((bend) => bend.to > bend.from && bend.rate > 0)
    .sort((a, b) => a.from - b.from);
}

function stretched(bends: Bend[], seconds: number): number {
  let out = seconds;
  for (const bend of bends) {
    if (seconds <= bend.from) break;
    out += (Math.min(seconds, bend.to) - bend.from) * (1 / bend.rate - 1);
  }
  return out;
}

function unstretched(bends: Bend[], seconds: number): number {
  let extra = 0;
  for (const bend of bends) {
    const from = bend.from + extra;
    if (seconds <= from) break;
    const length = (bend.to - bend.from) / bend.rate;
    if (seconds < from + length) return bend.from + (seconds - from) * bend.rate;
    extra += length - (bend.to - bend.from);
  }
  return seconds - extra;
}

function splitPieces(pieces: Span[], speeds: ClipSpeed[]): Span[] {
  const edges = edgesOf(speeds).sort((a, b) => a - b);
  return pieces.flatMap((piece) => {
    const inside = edges.filter((edge) => edge > piece.startSeconds && edge < piece.endSeconds);
    const turns = [...new Set([piece.startSeconds, ...inside, piece.endSeconds])];
    return turns.slice(1).map((endSeconds, index) => ({ startSeconds: turns[index], endSeconds }));
  });
}

export function timeView(removed: Span[], duration: number, speeds: ClipSpeed[] = []): TimeView {
  const holes = merged(removed);
  const bends = bendsOf(speeds, holes);
  const length = Math.max(0, stretched(bends, duration - hollowed(holes, 0, duration)));
  const view = (seconds: number) => stretched(bends, toView(holes, seconds));
  const source = (seconds: number) => fromView(holes, unstretched(bends, seconds));
  return {
    whole: duration,
    length,
    pieces: splitPieces(keptPieces(holes, duration), speeds),
    holes,
    toView: view,
    fromView: source,
    percent: (seconds) => (length > 0 ? (view(seconds) / length) * 100 : 0),
    shift: (seconds, by) => source(view(seconds) + by),
  };
}

export function tidy(value: number): number {
  return Number(value.toFixed(3));
}

export function laneWindow(
  own: LaneWindow | undefined,
  start: number,
  end: number,
): { from: number; to: number; start: number | null; end: number | null } {
  const kept = own ?? NO_WINDOW;
  const from = kept.start === null ? null : clamp(kept.start, start, end - MIN_LENGTH);
  const to = kept.end === null ? null : clamp(kept.end, (from ?? start) + MIN_LENGTH, end);
  return { from: from ?? start, to: to ?? end, start: from, end: to };
}

export function formatTime(seconds: number, digits = 1): string {
  const scale = 10 ** digits;
  const parts = Math.floor(Math.max(0, seconds) * scale + 0.001);
  const whole = Math.floor(parts / scale);
  const clock = `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, "0")}`;
  return `${clock}.${String(parts % scale).padStart(digits, "0")}`;
}

export function formatTick(seconds: number, step: number): string {
  const tenths = Math.round(seconds * 10);
  const whole = Math.floor(tenths / 10);
  const clock = `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, "0")}`;
  return step >= 1 ? clock : `${clock}.${tenths % 10}`;
}

const FALLBACK_FPS = 30;
const FRAME_SLACK = 0.01;

export function frameRate(fps: number | null | undefined): number {
  return fps && Number.isFinite(fps) && fps >= 1 ? fps : FALLBACK_FPS;
}

function shownFrame(seconds: number, fps: number): number {
  return Math.max(0, Math.floor(seconds * fps + FRAME_SLACK));
}

export function frameStart(seconds: number, fps: number): number {
  return shownFrame(seconds, fps) / fps;
}

function firstFrameFrom(seconds: number, fps: number): number {
  return Math.max(0, Math.ceil(seconds * fps - FRAME_SLACK));
}

function middleOf(frame: number, fps: number): number {
  return (Math.max(0, frame) + 0.5) / fps;
}

export function beforeFrame(seconds: number, fps: number): number {
  const frame = shownFrame(seconds, fps);
  return frame === 0 ? 0 : (frame - 0.25) / fps;
}

export function afterFrame(seconds: number, fps: number): number {
  return (shownFrame(seconds, fps) + 0.75) / fps;
}

export function stepFrame(view: TimeView, seconds: number, fps: number, by: 1 | -1): number {
  const next = middleOf(shownFrame(seconds, fps) + by, fps);
  const hole = view.holes.find((span) => next >= span.startSeconds && next < span.endSeconds);
  if (!hole) return Math.min(next, view.whole);
  if (by > 0) {
    const after = middleOf(firstFrameFrom(hole.endSeconds, fps), fps);
    return after < view.whole ? after : seconds;
  }
  const before = firstFrameFrom(hole.startSeconds, fps) - 1;
  return before < 0 ? seconds : middleOf(before, fps);
}

const OVERLAY_SECONDS = 3;

export function overlaySpan(view: TimeView, at: number, start: number, end: number): Span {
  const first = view.toView(start);
  const last = view.toView(end);
  const length = Math.min(OVERLAY_SECONDS, last - first);
  const from = clamp(view.toView(clamp(at, start, end)), first, last - length);
  return {
    startSeconds: tidy(view.fromView(from)),
    endSeconds: tidy(Math.min(end, view.fromView(from + length))),
  };
}

export const SNAP_PIXELS = 8;

export function snapOffset(edges: number[], targets: number[], reach: number): number {
  let best = 0;
  let nearest = reach;
  for (const edge of edges) {
    for (const target of targets) {
      const apart = Math.abs(target - edge);
      if (apart <= nearest) {
        nearest = apart;
        best = target - edge;
      }
    }
  }
  return best;
}

export function edgesOf(spans: Span[]): number[] {
  return spans.flatMap((span) => [span.startSeconds, span.endSeconds]);
}
