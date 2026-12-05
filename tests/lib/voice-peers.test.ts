import { test } from "node:test";
import assert from "node:assert/strict";
import { DEFAULT_PEER_VOICE, peerVoice, withPeerVoice } from "../../src/lib/voice-call.ts";

const ALEX = "0f3c2b1a-1111-4222-8333-944455556666";

test("an unknown player is heard at full volume", () => {
  assert.deepEqual(peerVoice({}, ALEX), { volume: 100, muted: false });
  assert.deepEqual(DEFAULT_PEER_VOICE, { volume: 100, muted: false });
});

test("a player's settings are found regardless of uuid spelling", () => {
  const peers = { [ALEX]: { volume: 40, muted: true } };
  assert.deepEqual(peerVoice(peers, ALEX.replace(/-/g, "").toUpperCase()), { volume: 40, muted: true });
});

test("changing a player keeps others and resetting to default forgets them", () => {
  const other = "11111111-2222-4333-8444-555555555555";
  const peers = withPeerVoice({ [other]: { volume: 150, muted: false } }, ALEX, { volume: 30, muted: false });
  assert.deepEqual(peerVoice(peers, ALEX), { volume: 30, muted: false });
  assert.deepEqual(peerVoice(peers, other), { volume: 150, muted: false });
  const reset = withPeerVoice(peers, ALEX.toUpperCase(), DEFAULT_PEER_VOICE);
  assert.deepEqual(Object.keys(reset), [other]);
});
