import { test } from "node:test";
import assert from "node:assert/strict";
import { endCue, ringTone, voiceCues } from "../../src/lib/voice-sounds.ts";
import {
  IDLE_VOICE,
  type CallView,
  type VoiceView,
} from "../../src/lib/voice-call.ts";

const ME = "00000000-0000-0000-0000-000000000001";
const FRIEND = "00000000-0000-0000-0000-000000000002";
const OTHER = "00000000-0000-0000-0000-000000000003";
const GROUP = "00000000-0000-0000-0000-000000000007";

function member(uuid: string) {
  return { uuid, muted: false, deafened: false };
}

function call(members: string[], ringing: string[] = []): CallView {
  return {
    group: GROUP,
    caller: ME,
    startedAt: 1_000,
    joined: true,
    members: members.map(member),
    ringing: ringing.map((uuid) => ({ uuid, msLeft: 20_000 })),
  };
}

function inCall(
  members: string[],
  overrides: Partial<VoiceView> = {},
  ringing: string[] = [],
): VoiceView {
  return {
    ...IDLE_VOICE,
    me: ME,
    phase: "inCall",
    group: GROUP,
    calls: [call(members, ringing)],
    ...overrides,
  };
}

const idle: VoiceView = { ...IDLE_VOICE, me: ME };

test("joining a call where someone already talks chimes", () => {
  assert.deepEqual(voiceCues(idle, inCall([ME, FRIEND])), ["call_join"]);
});

test("starting a call alone stays quiet until someone answers", () => {
  assert.deepEqual(voiceCues(idle, inCall([ME], {}, [FRIEND])), []);
  assert.deepEqual(
    voiceCues(inCall([ME], {}, [FRIEND]), inCall([ME, FRIEND])),
    ["call_join"],
  );
});

test("someone leaving the call plays the leave sound", () => {
  assert.deepEqual(
    voiceCues(inCall([ME, FRIEND, OTHER]), inCall([ME, FRIEND])),
    ["call_leave"],
  );
});

test("leaving the call yourself plays the hang-up sound", () => {
  assert.deepEqual(voiceCues(inCall([ME, FRIEND]), idle), ["hang_up"]);
});

test("mute and deafen toggles each have their own sound", () => {
  assert.deepEqual(
    voiceCues(inCall([ME, FRIEND]), inCall([ME, FRIEND], { muted: true })),
    ["mute_on"],
  );
  assert.deepEqual(
    voiceCues(inCall([ME, FRIEND], { muted: true }), inCall([ME, FRIEND])),
    ["mute_off"],
  );
  assert.deepEqual(
    voiceCues(
      inCall([ME, FRIEND]),
      inCall([ME, FRIEND], { deafened: true, muted: true }),
    ),
    ["deafen_on"],
  );
  assert.deepEqual(
    voiceCues(
      inCall([ME, FRIEND], { deafened: true, muted: true }),
      inCall([ME, FRIEND]),
    ),
    ["deafen_off"],
  );
});

test("nothing changing plays nothing", () => {
  assert.deepEqual(voiceCues(inCall([ME, FRIEND]), inCall([ME, FRIEND])), []);
  assert.deepEqual(voiceCues(idle, idle), []);
});

test("an outgoing call rings until someone answers", () => {
  assert.equal(ringTone({ ...idle, phase: "dialing" }), "outgoing_ring");
  assert.equal(ringTone(inCall([ME], {}, [FRIEND])), "outgoing_ring");
  assert.equal(ringTone(inCall([ME, FRIEND])), null);
});

test("an incoming call rings while you are not in a call", () => {
  const ring = {
    group: GROUP,
    from: FRIEND,
    fromName: "Friend",
    ringMs: 20_000,
  };
  assert.equal(ringTone({ ...idle, rings: [ring] }), "incoming_ring");
  assert.equal(ringTone(idle), null);
});

test("a declined or unanswered call plays the declined sound, a normal end does not", () => {
  assert.equal(endCue("declined"), "call_declined");
  assert.equal(endCue("timeout"), "call_declined");
  assert.equal(endCue("unavailable"), "call_declined");
  assert.equal(endCue("ended"), null);
  assert.equal(endCue("answered"), null);
});
