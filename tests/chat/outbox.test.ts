import { test } from "node:test";
import assert from "node:assert/strict";
import { createLine, hasArrived, toChatMessage, type OutgoingMessage } from "../../src/lib/outbox.ts";
import type { ChatMessage } from "../../src/store/chat-store.ts";

const outgoing = (change: Partial<OutgoingMessage> = {}): OutgoingMessage => ({
  id: "local-1", chatId: "c1", senderId: "me", content: "hi", files: [], images: [], replyTo: null, createdAt: 5,
  delivery: "sending", reason: "", sent: null, ...change,
});
const message = (id: string, content: string): ChatMessage => toChatMessage(outgoing({ id, content }));

test("a message coming in with the same nonce replaces the waiting one", () => {
  assert.equal(hasArrived(outgoing(), [message("m1", "old"), { ...message("m2", "hi"), nonce: "local-1" }]), true);
});

test("sending the same text twice keeps the second one waiting", () => {
  assert.equal(hasArrived(outgoing({ id: "local-2" }), [{ ...message("m2", "hi"), nonce: "local-1" }]), false);
});

test("without a nonce the answer of the server is matched by its id", () => {
  const sent = message("m7", "hi");
  assert.equal(hasArrived(outgoing({ sent }), [message("m2", "hi")]), false);
  assert.equal(hasArrived(outgoing({ sent }), [message("m2", "hi"), sent]), true);
});

test("messages of one chat leave in order, also after a failed one", async () => {
  const inLine = createLine();
  const order: string[] = [];
  const slow = inLine("c1", async () => {
    await new Promise((done) => setTimeout(done, 5));
    order.push("first");
    throw new Error("no connection");
  });
  const next = inLine("c1", async () => void order.push("second"));
  await assert.rejects(slow);
  await next;
  assert.deepEqual(order, ["first", "second"]);
});
