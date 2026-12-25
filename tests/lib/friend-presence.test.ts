import { test } from "node:test";
import assert from "node:assert/strict";
import { chosenState, withPresence } from "../../src/lib/friend-presence.ts";
import type { FriendsFriendUser } from "../../src/store/friends-store";

const LAUNCHER = ["launcher"];
const friend = (change: Partial<FriendsFriendUser> = {}): FriendsFriendUser => ({
  uuid: "00000000-0000-4000-8000-000000000001", username: "Dev", state: "OFFLINE", gameState: "OFFLINE", clients: [], server: null, pingEnabled: true, ...change,
});

test("an open launcher counts as online, like an open Discord", () => {
  assert.equal(withPresence(friend(), { clients: LAUNCHER }).state, "ONLINE");
  assert.equal(withPresence(friend({ clients: LAUNCHER }), { clients: [] }).state, "OFFLINE");
});

test("leaving the game keeps a friend with an open launcher online, but not on the server", () => {
  const playing = friend({ state: "BUSY", gameState: "BUSY", clients: ["game", "launcher"], server: "play.example.org" });
  const left = withPresence(playing, { gameState: "OFFLINE" });
  assert.deepEqual([left.state, left.server], ["ONLINE", null]);
});

test("the chosen status wins over the open launcher", () => {
  assert.equal(withPresence(friend({ clients: LAUNCHER }), chosenState("AFK")).state, "AFK");
});

test("going invisible does not leave the launcher behind as a trace", () => {
  const hidden = withPresence(friend({ state: "ONLINE", gameState: "ONLINE", clients: LAUNCHER }), chosenState("INVISIBLE"));
  assert.deepEqual([hidden.state, hidden.clients], ["INVISIBLE", []]);
  assert.equal(withPresence(hidden, { gameState: "OFFLINE" }).state, "OFFLINE");
});
