import type { ShareView } from "./share.ts";
import { sameUuid } from "./uuid.ts";

export type VoicePhase = "idle" | "dialing" | "joining" | "inCall" | "moved";

export interface CallMemberView {
  uuid: string;
  muted: boolean;
  deafened: boolean;
}

export interface CallView {
  group: string;
  caller: string;
  startedAt: number;
  joined: boolean;
  members: CallMemberView[];
  ringing: { uuid: string; msLeft: number }[];
  shares?: ShareView[];
}

export interface RingView {
  group: string;
  from: string;
  fromName: string | null;
  ringMs: number;
}

export interface VoiceView {
  enabled: boolean;
  me: string;
  phase: VoicePhase;
  group: string | null;
  movedTo: string | null;
  waiting: boolean;
  calls: CallView[];
  rings: RingView[];
  audioConnected: boolean;
  microphone: boolean;
  muted: boolean;
  deafened: boolean;
}

export interface CallCard {
  type: "call";
  callId: string;
  startedAt: number;
  endedAt: number | null;
  participants: string[];
  missed: string[];
}

export interface CallTile {
  uuid: string;
  ringing: boolean;
  muted: boolean;
  deafened: boolean;
}

export type ChatCalls = Record<string, string>;

export interface AudioDevice {
  id: string;
  name: string;
  isDefault: boolean;
}

export interface AudioDevices {
  inputs: AudioDevice[];
  outputs: AudioDevice[];
  input: string | null;
  output: string | null;
}

export const IDLE_VOICE: VoiceView = {
  enabled: false,
  me: "",
  phase: "idle",
  group: null,
  movedTo: null,
  waiting: false,
  calls: [],
  rings: [],
  audioConnected: false,
  microphone: true,
  muted: false,
  deafened: false,
};

const EXPLAINED_ENDS = ["declined", "timeout", "cancelled", "ended", "unavailable", "not_allowed", "rate_limited", "full", "no_response"];

export function callEndMessageKey(reason: string): string | null {
  if (reason === "answered") return null;
  return `voice.end.${EXPLAINED_ENDS.includes(reason) ? reason : "other"}`;
}

export function formatCallDuration(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const seconds = String(total % 60).padStart(2, "0");
  return hours > 0 ? `${hours}:${String(minutes).padStart(2, "0")}:${seconds}` : `${minutes}:${seconds}`;
}

export function isLinked(view: VoiceView): boolean {
  return view.phase !== "idle";
}

export function currentCall(view: VoiceView): CallView | null {
  return view.calls.find((call) => call.joined) ?? null;
}

export function callOnThisDevice(view: VoiceView): CallView | null {
  return view.phase === "moved" ? null : currentCall(view);
}

function people(call: CallView): string[] {
  return [call.caller, ...call.members.map((m) => m.uuid), ...call.ringing.map((r) => r.uuid)];
}

export function callForChat(view: VoiceView, chatId: string, chatMembers: string[], chatCalls: ChatCalls): CallView | null {
  const known = chatCalls[chatId];
  const byId = known ? view.calls.find((call) => call.group === known) : undefined;
  if (byId) return byId;
  if (chatMembers.length !== 2) return null;
  const ours = view.calls.find((call) => people(call).every((uuid) => chatMembers.some((m) => sameUuid(m, uuid))));
  return ours ?? callWithoutChat(view, chatMembers, chatCalls);
}

function callWithoutChat(view: VoiceView, chatMembers: string[], chatCalls: ChatCalls): CallView | null {
  const call = currentCall(view);
  if (!call || Object.values(chatCalls).includes(call.group)) return null;
  return chatMembers.every((uuid) => call.members.some((m) => sameUuid(m.uuid, uuid))) ? call : null;
}

export function callTiles(call: CallView): CallTile[] {
  const tiles: CallTile[] = call.members.map((m) => ({ uuid: m.uuid, ringing: false, muted: m.muted, deafened: m.deafened }));
  for (const ring of call.ringing) {
    if (!tiles.some((t) => sameUuid(t.uuid, ring.uuid))) tiles.push({ uuid: ring.uuid, ringing: true, muted: false, deafened: false });
  }
  return tiles;
}

export function inviteCandidates(call: CallView, friends: string[]): string[] {
  const taken = people(call);
  return friends.filter((friend) => !taken.some((uuid) => sameUuid(uuid, friend)));
}

export function callCardSummary(card: CallCard, me: string): { state: "running" | "missed" | "ended"; durationMs: number | null } {
  if (card.endedAt == null) return { state: "running", durationMs: null };
  const durationMs = Math.max(0, card.endedAt - card.startedAt);
  return { state: card.missed.some((uuid) => sameUuid(uuid, me)) ? "missed" : "ended", durationMs };
}

export function isCallCard(card: unknown): card is CallCard {
  return !!card && typeof card === "object" && (card as { type?: unknown }).type === "call";
}

export function stageShown(call: CallView | null, dialing: boolean): boolean {
  return dialing || (!!call && (call.joined || call.members.length > 0));
}

const MOVED_TARGETS = ["game", "launcher", "mobile"];

export function movedKey(movedTo: string | null): string {
  return `voice.moved.${movedTo && MOVED_TARGETS.includes(movedTo) ? movedTo : "other"}`;
}

export const VOICE_OFFLINE = "voice_offline";

export function commandErrorKey(error: unknown): string {
  const text = typeof error === "string" ? error : JSON.stringify(error ?? null);
  if (text.includes(VOICE_OFFLINE)) return "voice.offline";
  if (text.includes("voice_busy")) return "voice.settings.mic_test_busy";
  if (text.includes("no microphone")) return "voice.no_microphone";
  return "voice.end.unavailable";
}

export function chatCallTiles(call: CallView | null, me: string, peer: string): CallTile[] {
  if (call) return callTiles(call);
  return [
    { uuid: me, ringing: false, muted: false, deafened: false },
    { uuid: peer, ringing: true, muted: false, deafened: false },
  ];
}

export type CallMode = "joined" | "outside" | "incoming";

export function callMode(call: CallView | null, rings: RingView[]): CallMode {
  if (!call || call.joined) return "joined";
  return rings.some((r) => r.group === call.group) ? "incoming" : "outside";
}

export const METER_FLOOR_DB = -60;

export function meterPercent(db: number): number {
  return Math.round(Math.min(1, Math.max(0, (db - METER_FLOOR_DB) / -METER_FLOOR_DB)) * 100);
}

export interface PeerVoice {
  volume: number;
  muted: boolean;
}

export type PeerVoices = Record<string, PeerVoice>;

export const DEFAULT_PEER_VOICE: PeerVoice = { volume: 100, muted: false };

function peerKey(peers: PeerVoices, uuid: string): string | undefined {
  return Object.keys(peers).find((key) => sameUuid(key, uuid));
}

export function peerVoice(peers: PeerVoices, uuid: string): PeerVoice {
  const key = peerKey(peers, uuid);
  return key ? peers[key] : DEFAULT_PEER_VOICE;
}

export function withPeerVoice(peers: PeerVoices, uuid: string, peer: PeerVoice): PeerVoices {
  const key = peerKey(peers, uuid);
  const rest = Object.fromEntries(Object.entries(peers).filter(([k]) => k !== key));
  const isDefault = peer.volume === DEFAULT_PEER_VOICE.volume && peer.muted === DEFAULT_PEER_VOICE.muted;
  return isDefault ? rest : { ...rest, [key ?? uuid]: peer };
}

export interface Speaking {
  me: boolean;
  peers: string[];
}

export function isHeardSpeaking(speaking: Speaking, me: string | null | undefined, muted: boolean, peers: PeerVoices, uuid: string): boolean {
  if (sameUuid(uuid, me)) return speaking.me && !muted;
  return !peerVoice(peers, uuid).muted && speaking.peers.some((p) => sameUuid(p, uuid));
}
