import type { TimeView } from "./shared";

export interface Song {
  file: string;
  label: string;
  fromSeconds: number;
  volume: number;
  fadeSeconds: number;
}

export const MAX_FADE_SECONDS = 10;

const DEFAULT_VOLUME = 60;
const DEFAULT_FADE_SECONDS = 1.5;

export function newSong(picked: { file: string; label: string }, previous: Song | null): Song {
  return {
    file: picked.file,
    label: picked.label,
    fromSeconds: 0,
    volume: previous?.volume ?? DEFAULT_VOLUME,
    fadeSeconds: previous?.fadeSeconds ?? DEFAULT_FADE_SECONDS,
  };
}

function numberIn(value: unknown, low: number, high: number, fallback: number): number {
  return typeof value === "number" && Number.isFinite(value) ? Math.min(high, Math.max(low, value)) : fallback;
}

export function songFrom(saved: unknown[]): Song | null {
  const song = saved[0] as Partial<Song> | undefined;
  if (!song || typeof song.file !== "string" || song.file === "") return null;
  return {
    file: song.file,
    label: typeof song.label === "string" ? song.label : "",
    fromSeconds: numberIn(song.fromSeconds, 0, Number.MAX_SAFE_INTEGER, 0),
    volume: Math.round(numberIn(song.volume, 0, 100, DEFAULT_VOLUME)),
    fadeSeconds: numberIn(song.fadeSeconds, 0, MAX_FADE_SECONDS, DEFAULT_FADE_SECONDS),
  };
}

export interface MusicStretch {
  from: number;
  to: number;
}

export function songLength(song: Song, view: TimeView, { from, to }: MusicStretch, whole: number | null): number {
  const result = Math.max(0, view.toView(to) - view.toView(from));
  return whole === null ? result : Math.min(result, Math.max(0, whole - song.fromSeconds));
}

export interface MusicMoment {
  at: number;
  gain: number;
}

export function musicAt(
  song: Song,
  view: TimeView,
  stretch: MusicStretch,
  whole: number | null,
  seconds: number,
): MusicMoment | null {
  const passed = view.toView(seconds) - view.toView(stretch.from);
  const length = songLength(song, view, stretch, whole);
  if (passed < 0 || passed >= length) return null;
  const fade = Math.min(song.fadeSeconds, length);
  const fading = fade > 0 ? Math.min(1, (length - passed) / fade) : 1;
  return { at: song.fromSeconds + passed, gain: (song.volume / 100) * fading };
}
