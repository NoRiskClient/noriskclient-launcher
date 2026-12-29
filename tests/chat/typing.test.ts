import { test } from "node:test";
import assert from "node:assert/strict";
import { applyTyping, createTypingPulse, TYPING_RENEW_MS } from "../../src/lib/typing.ts";

test("a friend types until the server says stop", () => {
  const typing = applyTyping({}, { chatId: "c1", userId: "dev", typing: true });
  assert.deepEqual(typing, { c1: "dev" });
  assert.deepEqual(applyTyping(typing, { chatId: "c1", userId: "dev", typing: false }), {});
});

test("somebody else's stop or message changes nothing", () => {
  const typing = { c1: "dev" };
  assert.equal(applyTyping(typing, { chatId: "c1", userId: "mira", typing: false }), typing);
  assert.equal(applyTyping(typing, { chatId: "c2", userId: "dev", typing: false }), typing);
});

test("typing is announced at most every two seconds, never for empty text, and at once after sending", () => {
  let time = 0;
  let sent = 0;
  const pulse = createTypingPulse(() => sent++, () => time);
  pulse.typed("   ");
  assert.equal(sent, 0);
  pulse.typed("h");
  pulse.typed("he");
  assert.equal(sent, 1);
  time = TYPING_RENEW_MS;
  pulse.typed("hey");
  assert.equal(sent, 2);
  pulse.reset();
  pulse.typed("a");
  assert.equal(sent, 3);
});
