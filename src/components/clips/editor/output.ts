import type { ClipFraming, ExportedClip, ExportedGif, TrimmedClip } from "../../../services/clip-service";
import type { ClipFades } from "./fades";

export type OutputFormat = "mp4" | "gif";

export type OutputQuality = "standard" | "bitrate" | "size";

export interface ClipOutput {
  format: OutputFormat;
  quality: OutputQuality;
  mbits: number;
  megabytes: number;
}

export const DEFAULT_OUTPUT: ClipOutput = { format: "mp4", quality: "standard", mbits: 16, megabytes: 20 };

export const MBITS = { min: 1, max: 60 };

export const DISCORD_LIMITS = [10, 20, 50];

export const GIF_SECONDS = 10;

const BYTES_PER_MEGABYTE = 1_000_000;
const SOUND_KBPS = 200;
const FEWEST_KBPS = 500;
const POOR_KBPS = 1_500;

export function outputLimits(output: ClipOutput): { bitrateKbps: number | null; maxBytes: number | null } {
  if (output.format === "gif" || output.quality === "standard") return { bitrateKbps: null, maxBytes: null };
  if (output.quality === "bitrate") return { bitrateKbps: Math.round(output.mbits * 1000), maxBytes: null };
  return { bitrateKbps: null, maxBytes: output.megabytes * BYTES_PER_MEGABYTE };
}

export type TracksBlocked = "none" | "size" | null;

export function tracksBlocked(output: ClipOutput, separate: number): TracksBlocked {
  if (separate === 0) return "none";
  return output.quality === "size" ? "size" : null;
}

export function keepsTracks(wanted: boolean, output: ClipOutput, separate: number): boolean {
  return wanted && output.format === "mp4" && tracksBlocked(output, separate) === null;
}

export type OutputWarning = "too_long" | "poor" | "gif_cut" | null;

export function outputWarning(output: ClipOutput, seconds: number): OutputWarning {
  if (output.format === "gif") return seconds > GIF_SECONDS ? "gif_cut" : null;
  if (output.quality !== "size" || seconds <= 0) return null;
  const kbps = (output.megabytes * BYTES_PER_MEGABYTE * 8) / seconds / 1000 - SOUND_KBPS;
  if (kbps < FEWEST_KBPS) return "too_long";
  return kbps < POOR_KBPS ? "poor" : null;
}

export interface MadeClip {
  path: string;
  gif: boolean;
  durationSeconds: number;
  sizeBytes: number;
}

export function madeClip(clip: ExportedClip | TrimmedClip): MadeClip {
  return { path: clip.path, gif: false, durationSeconds: clip.duration_seconds, sizeBytes: clip.size_bytes };
}

export function madeGif(gif: ExportedGif): MadeClip {
  return { path: gif.path, gif: true, durationSeconds: gif.durationSeconds, sizeBytes: gif.sizeBytes };
}

interface Edited extends ClipFraming {
  overlays: unknown[];
  removed: unknown[];
  blanked: unknown[];
  hushed: unknown[];
  videoStart: number | null;
  song: unknown;
  zooms: unknown[];
  speeds: unknown[];
  effects: unknown[];
  fades: ClipFades;
  keepTracks: boolean;
  output: ClipOutput;
}

export function canCopy(edit: Edited): boolean {
  return (
    edit.output.format === "mp4" &&
    edit.output.quality === "standard" &&
    edit.overlays.length === 0 &&
    edit.shape === "original" &&
    edit.removed.length === 0 &&
    edit.blanked.length === 0 &&
    edit.hushed.length === 0 &&
    edit.videoStart === null &&
    edit.song === null &&
    edit.zooms.length === 0 &&
    edit.speeds.length === 0 &&
    edit.effects.length === 0 &&
    edit.fades.fadeIn === 0 &&
    edit.fades.fadeOut === 0 &&
    !edit.keepTracks
  );
}
