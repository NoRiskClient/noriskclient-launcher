import { test } from "node:test";
import assert from "node:assert/strict";
import { canWatch, mergeSources, shareBlock, shareFailureKey, type ShareSource } from "../../src/lib/share.ts";
import { callOnThisDevice, IDLE_VOICE, type CallView } from "../../src/lib/voice-call.ts";

const ME = "00000000-0000-0000-0000-000000000001";
const FRIEND = "00000000-0000-0000-0000-000000000002";

function call(sharers: string[], joined = true): CallView {
  return { group: "g", caller: ME, startedAt: 0, joined, members: [], ringing: [], shares: sharers.map((sharer) => ({ sharer, viewers: [] })) };
}

function source(id: string, isMinecraft = false): ShareSource {
  return { id, kind: "window", title: id, isMinecraft };
}

const ids = (sources: ShareSource[]) => sources.map((s) => s.id);

test("only a live friend in the joined call can be watched", () => {
  assert.equal(canWatch(call([FRIEND]), ME, FRIEND), true);
  assert.equal(canWatch(call([ME]), ME, ME), false);
  assert.equal(canWatch(call([]), ME, FRIEND), false);
  assert.equal(canWatch(call([FRIEND], false), ME, FRIEND), false);
});

test("a call taken over by another device cannot be watched here until it is taken back", () => {
  const view = { ...IDLE_VOICE, me: ME, group: "g", calls: [call([FRIEND])] };
  assert.equal(canWatch(callOnThisDevice({ ...view, phase: "moved", movedTo: "game" }), ME, FRIEND), false);
  assert.equal(canWatch(callOnThisDevice({ ...view, phase: "inCall" }), ME, FRIEND), true);
});

test("a full call blocks a fifth share but not the one already running", () => {
  const ready = { canSend: true, reason: null };
  assert.equal(shareBlock(ready, call(["a", "b", "c", "d"]), ME), "full");
  assert.equal(shareBlock(ready, call(["a", "b", "c", ME]), ME), null);
  assert.equal(shareBlock({ canSend: false, reason: "encoder" }, call([]), ME), "encoder");
  assert.equal(shareBlock({ canSend: false, reason: "new_reason" }, call([]), ME), "other");
});

test("the list starts with Minecraft and never moves under the pointer afterwards", () => {
  const first = mergeSources([], [source("a"), source("mc", true), source("b")]);
  assert.deepEqual(ids(first), ["mc", "a", "b"]);
  assert.deepEqual(ids(mergeSources(first, [source("new"), source("b"), source("mc", true)])), ["mc", "b", "new"]);
});

test("command errors become a known message", () => {
  assert.equal(shareFailureKey({ message: "gone", kind: "ScreenShare" }), "voice.share.error.gone");
  assert.equal(shareFailureKey("boom"), "voice.share.error.unavailable");
});
