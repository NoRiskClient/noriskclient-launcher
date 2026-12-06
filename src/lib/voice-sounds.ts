import { sameUuid } from "./uuid.ts";
import type { CallView, VoiceView } from "./voice-call.ts";

export type VoiceCue =
  | "call_join"
  | "call_leave"
  | "hang_up"
  | "mute_on"
  | "mute_off"
  | "deafen_on"
  | "deafen_off"
  | "call_declined";
export type RingTone = "incoming_ring" | "outgoing_ring";

const DECLINED_ENDS = [
  "declined",
  "timeout",
  "unavailable",
  "no_response",
  "not_allowed",
  "full",
  "rate_limited",
];

function ownCall(view: VoiceView): CallView | null {
  if (view.phase !== "inCall" || !view.group) return null;
  return view.calls.find((call) => sameUuid(call.group, view.group)) ?? null;
}

function memberCount(view: VoiceView): number {
  return ownCall(view)?.members.length ?? 0;
}

function membershipCue(prev: VoiceView, next: VoiceView): VoiceCue | null {
  const wasIn = prev.phase === "inCall";
  if (wasIn && next.phase === "idle") return "hang_up";
  if (next.phase !== "inCall") return null;
  const before = wasIn ? memberCount(prev) : 1;
  const after = memberCount(next);
  if (after > before && after > 1) return "call_join";
  if (wasIn && after < before) return "call_leave";
  return null;
}

function toggleCue(prev: VoiceView, next: VoiceView): VoiceCue | null {
  if (prev.phase !== "inCall" || next.phase !== "inCall") return null;
  if (prev.deafened !== next.deafened)
    return next.deafened ? "deafen_on" : "deafen_off";
  if (prev.muted !== next.muted) return next.muted ? "mute_on" : "mute_off";
  return null;
}

export function voiceCues(prev: VoiceView, next: VoiceView): VoiceCue[] {
  return [membershipCue(prev, next), toggleCue(prev, next)].filter(
    (cue): cue is VoiceCue => cue !== null,
  );
}

export function ringTone(view: VoiceView): RingTone | null {
  if (view.phase === "dialing") return "outgoing_ring";
  const call = ownCall(view);
  if (call)
    return call.members.length <= 1 && call.ringing.length > 0
      ? "outgoing_ring"
      : null;
  return view.rings.length > 0 ? "incoming_ring" : null;
}

export function endCue(reason: string): VoiceCue | null {
  return DECLINED_ENDS.includes(reason) ? "call_declined" : null;
}
