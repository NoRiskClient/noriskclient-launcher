import { test } from "node:test";
import assert from "node:assert/strict";
import {
  callCardSummary,
  callEndMessageKey,
  callForChat,
  callTiles,
  formatCallDuration,
  IDLE_VOICE,
  inviteCandidates,
  isLinked,
  stageShown,
  chatCallTiles,
  callMode,
  meterPercent,
  movedKey,
  commandErrorKey,
  type CallView,
  type VoiceView,
} from "../../src/lib/voice-call.ts";

const ME = "00000000-0000-0000-0000-000000000001";
const FRIEND = "00000000-0000-0000-0000-000000000002";
const OTHER = "00000000-0000-0000-0000-000000000003";
const GROUP = "00000000-0000-0000-0000-000000000007";

function call(overrides: Partial<CallView> = {}): CallView {
  return { group: GROUP, caller: FRIEND, startedAt: 1_000, joined: false, members: [], ringing: [], ...overrides };
}

function view(calls: CallView[], overrides: Partial<VoiceView> = {}): VoiceView {
  return { ...IDLE_VOICE, me: ME, calls, ...overrides };
}

const member = (uuid: string, muted = false, deafened = false) => ({ uuid, muted, deafened });

test("refusals and failures get a short explanation", () => {
  for (const reason of ["not_allowed", "rate_limited", "unavailable", "full", "ended", "no_response"]) {
    assert.equal(callEndMessageKey(reason), `voice.end.${reason}`);
  }
});

test("quiet endings show nothing and unknown reasons fall back", () => {
  assert.equal(callEndMessageKey("answered"), null);
  assert.equal(callEndMessageKey("something_new"), "voice.end.other");
});

test("the call timer shows minutes and seconds, hours only when needed", () => {
  assert.equal(formatCallDuration(0), "0:00");
  assert.equal(formatCallDuration(65_400), "1:05");
  assert.equal(formatCallDuration(3_725_000), "1:02:05");
  assert.equal(formatCallDuration(-5), "0:00");
});

test("only idle leaves the line free", () => {
  assert.equal(isLinked(IDLE_VOICE), false);
  for (const phase of ["dialing", "joining", "inCall", "moved"] as const) {
    assert.equal(isLinked({ ...IDLE_VOICE, phase }), true);
  }
});

test("a direct message finds the call made only of the two of us", () => {
  const ours = call({ members: [member(FRIEND)], ringing: [{ uuid: ME, msLeft: 5 }] });
  const group = call({ group: "g2", members: [member(FRIEND), member(OTHER)] });
  assert.equal(callForChat(view([group, ours]), "chat", [ME, FRIEND], {})?.group, GROUP);
  assert.equal(callForChat(view([group]), "chat", [ME, FRIEND], {}), null);
});

test("a chat finds its call by the remembered id first", () => {
  const group = call({ group: "g2", members: [member(FRIEND), member(OTHER)] });
  assert.equal(callForChat(view([group]), "chat", [ME, FRIEND], { chat: "g2" })?.group, "g2");
});

test("a joined group call without a chat of its own shows up with the people in it", () => {
  const group = call({ group: "g2", joined: true, members: [member(ME), member(FRIEND)], ringing: [{ uuid: OTHER, msLeft: 3 }] });
  assert.equal(callForChat(view([group]), "chat", [ME, FRIEND], {})?.group, "g2");
  assert.equal(callForChat(view([group]), "chat", [ME, OTHER], {}), null);
  assert.equal(callForChat(view([group]), "chat", [ME, FRIEND], { elsewhere: "g2" }), null);
});

test("stage tiles list members first, then who is still ringing, never twice", () => {
  const tiles = callTiles(call({ members: [member(ME), member(FRIEND, true)], ringing: [{ uuid: OTHER, msLeft: 3 }, { uuid: FRIEND, msLeft: 3 }] }));
  assert.deepEqual(
    tiles.map((t) => [t.uuid, t.ringing, t.muted]),
    [
      [ME, false, false],
      [FRIEND, false, true],
      [OTHER, true, false],
    ],
  );
});

test("only friends not already in or ringing can be invited", () => {
  const current = call({ members: [member(ME), member(FRIEND)], ringing: [{ uuid: OTHER, msLeft: 1 }] });
  const fourth = "00000000-0000-0000-0000-000000000004";
  assert.deepEqual(inviteCandidates(current, [FRIEND, OTHER, fourth]), [fourth]);
});

test("a call card tells running, missed and how long it lasted", () => {
  const card = { type: "call" as const, callId: GROUP, startedAt: 0, endedAt: null, participants: [FRIEND], missed: [] };
  assert.deepEqual(callCardSummary(card, ME), { state: "running", durationMs: null });
  assert.deepEqual(callCardSummary({ ...card, endedAt: 12 * 60_000, participants: [FRIEND, ME] }, ME), { state: "ended", durationMs: 12 * 60_000 });
  assert.deepEqual(callCardSummary({ ...card, endedAt: 1000, missed: [ME.toUpperCase()] }, ME), { state: "missed", durationMs: 1000 });
});

test("the chat band shows while dialing, while in the call and while others are in it", () => {
  assert.equal(stageShown(null, true), true);
  assert.equal(stageShown(null, false), false);
  assert.equal(stageShown(call({ members: [member(FRIEND)] }), false), true);
  assert.equal(stageShown(call({ joined: true }), false), true);
  assert.equal(stageShown(call(), false), false);
});

test("only known devices get their own moved text", () => {
  assert.equal(movedKey("game"), "voice.moved.game");
  assert.equal(movedKey("mobile"), "voice.moved.mobile");
  assert.equal(movedKey("launcher"), "voice.moved.launcher");
  assert.equal(movedKey("toaster"), "voice.moved.other");
  assert.equal(movedKey(null), "voice.moved.other");
});

test("a missing live connection reads as offline, everything else as unavailable", () => {
  assert.equal(commandErrorKey("voice_offline"), "voice.offline");
  assert.equal(commandErrorKey({ message: "voice_offline" }), "voice.offline");
  assert.equal(commandErrorKey(new Error("boom")), "voice.end.unavailable");
});

test("while dialing the rows show me and the friend ringing", () => {
  assert.deepEqual(
    chatCallTiles(null, ME, FRIEND).map((t) => [t.uuid, t.ringing]),
    [
      [ME, false],
      [FRIEND, true],
    ],
  );
  assert.deepEqual(chatCallTiles(call({ members: [member(FRIEND)] }), ME, FRIEND).map((t) => t.uuid), [FRIEND]);
});

test("the call section picks controls, join or answer buttons", () => {
  const running = call({ members: [member(FRIEND)] });
  assert.equal(callMode(null, []), "joined");
  assert.equal(callMode({ ...running, joined: true }, []), "joined");
  assert.equal(callMode(running, []), "outside");
  assert.equal(callMode(running, [{ group: GROUP, from: FRIEND, fromName: null, ringMs: 1 }]), "incoming");
});

test("the level meter maps decibels onto the bar", () => {
  assert.equal(meterPercent(-100), 0);
  assert.equal(meterPercent(-60), 0);
  assert.equal(meterPercent(-30), 50);
  assert.equal(meterPercent(0), 100);
  assert.equal(meterPercent(6), 100);
});

test("mic test errors explain themselves", () => {
  assert.equal(commandErrorKey("voice_busy"), "voice.settings.mic_test_busy");
  assert.equal(commandErrorKey({ message: "no microphone" }), "voice.no_microphone");
});
