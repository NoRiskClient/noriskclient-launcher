import { test } from "node:test";
import assert from "node:assert/strict";
import { isHeardSpeaking } from "../../src/lib/voice-call.ts";

const ME = "0f3c2b1a-1111-4222-8333-944455556666";
const ALEX = "11111111-2222-4333-8444-555555555555";

test("a talking friend shows as speaking", () => {
  assert.equal(isHeardSpeaking({ me: false, peers: [ALEX] }, ME, false, {}, ALEX), true);
});

test("a friend I muted locally never shows as speaking", () => {
  const peers = { [ALEX.toUpperCase()]: { volume: 100, muted: true } };
  assert.equal(isHeardSpeaking({ me: false, peers: [ALEX] }, ME, false, peers, ALEX), false);
});

test("I only show as speaking while my microphone is on", () => {
  assert.equal(isHeardSpeaking({ me: true, peers: [] }, ME, false, {}, ME), true);
  assert.equal(isHeardSpeaking({ me: true, peers: [] }, ME, true, {}, ME), false);
});

test("a silent friend does not show as speaking", () => {
  assert.equal(isHeardSpeaking({ me: true, peers: [] }, ME, false, {}, ALEX), false);
});
