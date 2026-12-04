import { test } from "node:test";
import assert from "node:assert/strict";
import { reportRequest } from "../../src/lib/report-request.ts";

const accused = "26a4fcde-de39-4ff0-8ea1-786582b7d8ee";

test("a reported chat message is sent with its id, the sender and all chosen reasons", () => {
  const request = reportRequest({ kind: "message", accused, name: "Steve", messageId: "m-1" }, ["HATE_SPEECH", "OTHER"], "rude");
  assert.equal(request.command, "report_chat_message");
  assert.deepEqual(request.args, { accused, messageId: "m-1", reasons: ["HATE_SPEECH", "OTHER"], note: "rude" });
});

test("a reported player is sent with the one chosen reason and no message", () => {
  const request = reportRequest({ kind: "player", accused, name: "Steve" }, ["INAPPROPRIATE_SKIN"], "");
  assert.equal(request.command, "report_player");
  assert.deepEqual(request.args, { accused, reason: "INAPPROPRIATE_SKIN", note: "" });
});

test("a reported McReal comment is sent with its post, the comment and all chosen reasons", () => {
  const request = reportRequest({ kind: "mcreal", accused, name: "Steve", postId: "p-1", commentId: "c-1" }, ["SPAM_OR_FRAUD"], "ad");
  assert.equal(request.command, "mcreal_report");
  assert.deepEqual(request.args, { accused, postId: "p-1", commentId: "c-1", reasons: ["SPAM_OR_FRAUD"], note: "ad" });
});
