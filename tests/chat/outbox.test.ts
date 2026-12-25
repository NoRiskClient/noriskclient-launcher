import { test } from "node:test";
import assert from "node:assert/strict";
import { createLine, findDelivered, hasArrived, toChatMessage, type OutgoingMessage } from "../../src/lib/outbox.ts";
import type { ChatMessage } from "../../src/store/chat-store.ts";

const outgoing = (change: Partial<OutgoingMessage> = {}): OutgoingMessage => ({
  id: "local-1", chatId: "c1", friendUuid: "friend", senderId: "me", sentAfter: 3, content: "hi", files: [], images: [], replyTo: null, createdAt: 5,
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

test("a message whose answer got lost is found by its text", () => {
  const lost = outgoing({ delivery: "failed" });
  const nobody = new Set<string>();
  assert.equal(findDelivered(lost, [message("m2", "hi")], nobody)?.id, "m2");
  assert.equal(findDelivered(lost, [message("m2", "hello")], nobody), undefined);
  assert.equal(findDelivered(lost, [{ ...message("m2", "hi"), senderId: "friend" }], nobody), undefined);
});

test("the same text from before sending or of another sent message does not count", () => {
  const lost = outgoing({ delivery: "failed" });
  assert.equal(findDelivered(lost, [{ ...message("m1", "hi"), createdAt: 3 }], new Set()), undefined);
  assert.equal(findDelivered(lost, [message("m2", "hi")], new Set(["m2"])), undefined);
  assert.equal(findDelivered(lost, [{ ...message("m2", "hi"), nonce: "local-9" }], new Set()), undefined);
});

test("images are only recognized by their nonce", () => {
  const lost = outgoing({ content: "", files: [new File([], "a.png")] });
  assert.equal(findDelivered(lost, [message("m2", "")], new Set()), undefined);
  assert.equal(findDelivered(lost, [{ ...message("m2", ""), nonce: "local-1" }], new Set())?.id, "m2");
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
