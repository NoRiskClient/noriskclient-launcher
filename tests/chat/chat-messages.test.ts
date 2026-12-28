import { test } from "node:test";
import assert from "node:assert/strict";
import { applyDelete, applySync, applyUpdate, hasReacted, lastEditable, leavesGap, messageActions, olderCursorAfter, withReaction } from "../../src/lib/chat-messages.ts";
import type { ChatMessage } from "../../src/store/chat-store";

const ME = "00000000-0000-4000-8000-000000000001";
const FRIEND = "00000000-0000-4000-8000-000000000002";
const CALL = { type: "call", callId: "g", startedAt: 1, endedAt: 2, participants: [], missed: [] };

const message = (id: string, extra: Partial<ChatMessage> = {}): ChatMessage => ({
  id, chatId: "c", senderId: FRIEND, content: id, createdAt: 1, editedAt: null, deleted: false, replyTo: null, reactions: [], images: [], card: null, ...extra,
});
const quoting = (id: string, original: string) =>
  message(id, { replyTo: { id: original, senderId: FRIEND, content: original, deleted: false } });

test("without backend actions only the old menu entries remain", () => {
  assert.deepEqual(messageActions(message("a"), false, false), ["copy", "report"]);
  assert.deepEqual(messageActions(message("a"), true, false), ["copy"]);
  assert.deepEqual(messageActions(message("a", { card: CALL }), true, false), []);
});

test("edit and delete are for own messages, call cards have no text to edit, deleted messages offer nothing", () => {
  assert.deepEqual(messageActions(message("a"), false, true), ["reply", "react", "copy", "report"]);
  assert.deepEqual(messageActions(message("a"), true, true), ["reply", "react", "copy", "edit", "delete"]);
  assert.deepEqual(messageActions(message("a", { card: CALL }), true, true), ["reply", "react", "delete"]);
  assert.deepEqual(messageActions(message("a", { deleted: true }), true, true), []);
});

test("the last own message that can be edited is found past deleted ones and calls", () => {
  const list = [
    message("a", { senderId: ME }),
    message("b", { senderId: ME, deleted: true }),
    message("c", { senderId: ME, card: CALL }),
    message("d"),
  ];
  assert.equal(lastEditable(list, ME)?.id, "a");
  assert.equal(lastEditable([message("d")], ME), undefined);
});

test("an update reaches the message and quotes of it, and never inserts a message that is not loaded", () => {
  const updated = applyUpdate([message("a"), quoting("b", "a")], message("a", { content: "new", editedAt: 5 }));
  assert.equal(updated[0].content, "new");
  assert.equal(updated[1].replyTo?.content, "new");
  const unloaded = applyUpdate([quoting("b", "old")], message("old", { content: "changed" }));
  assert.deepEqual(unloaded.map((m) => m.id), ["b"]);
  assert.equal(unloaded[0].replyTo?.content, "changed");
});

test("a deletion empties the message and its quotes", () => {
  const [gone, reply] = applyDelete([withReaction(message("a"), "🔥", ME, true), quoting("b", "a")], "a");
  assert.ok(gone.deleted);
  assert.equal(gone.content, "");
  assert.deepEqual(gone.reactions, []);
  assert.deepEqual(reply.replyTo, { id: "a", senderId: FRIEND, content: "", deleted: true });
});

test("a failed reaction can be undone without losing one that arrived meanwhile", () => {
  const mine = withReaction(message("a"), "🔥", ME, true);
  assert.ok(hasReacted(mine, "🔥", ME.toUpperCase().replace(/-/g, "")));
  assert.equal(withReaction(mine, "🔥", ME, true), mine);
  const both = withReaction(mine, "🔥", FRIEND, true);
  assert.deepEqual(withReaction(both, "🔥", ME, false).reactions, [{ emoji: "🔥", users: [FRIEND] }]);
  assert.deepEqual(withReaction(mine, "🔥", ME, false).reactions, []);
});

const synced = (messages: ChatMessage[], extra = {}) => ({ messages, next: null, older: [], reset: false, ...extra });
const at = (id: string, createdAt: number, extra: Partial<ChatMessage> = {}) => message(id, { createdAt, ...extra });

test("a sync adds and changes messages and keeps older loaded pages", () => {
  const current = [at("a", 1), at("b", 2), at("c", 3)];
  const result = applySync(current, synced([at("c", 3, { content: "edited" }), at("d", 4)], { older: [at("a", 1, { content: "old edit" })] }));
  assert.deepEqual(result.map((m) => m.content), ["old edit", "b", "edited", "d"]);
});

test("a change of an older message that is not loaded leaves no gap in the list", () => {
  const result = applySync([at("c", 3)], synced([at("c", 3)], { older: [at("a", 1)] }));
  assert.deepEqual(result.map((m) => m.id), ["c"]);
});

test("a reset drops what the server no longer has but keeps messages that came in meanwhile", () => {
  const current = [at("gone", 1), at("b", 2), at("live", 9)];
  const result = applySync(current, synced([at("b", 2), at("c", 3)], { reset: true }));
  assert.deepEqual(result.map((m) => m.id), ["b", "c", "live"]);
});

test("only a sync that shares no message with the known ones leaves a gap", () => {
  const known = [at("a", 1), at("b", 2)];
  assert.ok(leavesGap(known, synced([at("d", 4)], { next: "2" })));
  assert.ok(!leavesGap(known, synced([at("b", 2), at("c", 3)], { next: "2" })));
  assert.ok(!leavesGap(known, synced([at("d", 4)])));
  assert.ok(!leavesGap([], synced([at("d", 4)], { next: "2" })));
});

test("the first sync that works says where older messages start, later ones only after a reset", () => {
  assert.equal(olderCursorAfter(undefined, synced([], { next: "2" })), "2");
  assert.equal(olderCursorAfter(undefined, synced([])), null);
  assert.equal(olderCursorAfter("5", synced([], { next: "2" })), "5");
  assert.equal(olderCursorAfter(null, synced([], { next: "2" })), null);
  assert.equal(olderCursorAfter("5", synced([], { next: "2", reset: true })), "2");
});
