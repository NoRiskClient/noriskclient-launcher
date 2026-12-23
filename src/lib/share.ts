import { sameUuid } from "./uuid.ts";
import type { CallView } from "./voice-call.ts";

export const SHARE_QUALITIES = ["hd30", "fullHd30", "fullHd60"] as const;
export type ShareQuality = (typeof SHARE_QUALITIES)[number];

export const QUALITY_LABEL: Record<ShareQuality, string> = {
  hd30: "720p 30",
  fullHd30: "1080p 30",
  fullHd60: "1080p 60",
};

export interface ShareSource {
  id: string;
  kind: "window" | "screen";
  title: string;
  isMinecraft: boolean;
}

export interface ShareView {
  sharer: string;
  viewers: string[];
}

export interface OwnShare {
  phase: "idle" | "starting" | "live";
  source: ShareSource | null;
  quality: ShareQuality;
  failure: string | null;
}

export interface ShareAvailability {
  canSend: boolean;
  reason: string | null;
}

export const NOT_SHARING: OwnShare = { phase: "idle", source: null, quality: "hd30", failure: null };
export const SHARE_DISABLED = "disabled";
export const MAX_SHARES = 4;

const FAILURES = ["gone", "full", "server_lost"];
const BLOCKS = ["platform", "capture", "encoder", "full"];

export function callShares(call: CallView | null): ShareView[] {
  return call?.shares ?? [];
}

export function shareOf(call: CallView | null, sharer: string): ShareView | undefined {
  return callShares(call).find((share) => sameUuid(share.sharer, sharer));
}

export function canWatch(call: CallView | null, me: string, sharer: string): boolean {
  return !!call?.joined && !sameUuid(sharer, me) && !!shareOf(call, sharer);
}

export function shareBlock(availability: ShareAvailability, call: CallView | null, me: string): string | null {
  if (!availability.canSend) return BLOCKS.includes(availability.reason ?? "") ? availability.reason : "other";
  const others = callShares(call).filter((share) => !sameUuid(share.sharer, me));
  return others.length >= MAX_SHARES ? "full" : null;
}

export function shareFailureKey(error: unknown): string {
  const text = typeof error === "string" ? error : JSON.stringify(error ?? null);
  return `voice.share.error.${FAILURES.find((key) => text.includes(key)) ?? "unavailable"}`;
}

export function mergeSources(shown: ShareSource[], listed: ShareSource[]): ShareSource[] {
  const kept = shown.flatMap((old) => listed.find((source) => source.id === old.id) ?? []);
  const added = listed.filter((source) => !shown.some((old) => old.id === source.id));
  if (shown.length > 0) return [...kept, ...added];
  return [...added.filter((source) => source.isMinecraft), ...added.filter((source) => !source.isMinecraft)];
}
