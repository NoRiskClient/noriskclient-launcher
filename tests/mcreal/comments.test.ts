import { test } from "node:test";
import assert from "node:assert/strict";
import { COMMENT_MAX_LENGTH, canSendComment, commentsRemovedWith, mergeComments, remainingCharacters, replyThreadOf } from "../../src/lib/mcreal-comments.ts";

test("a reply to a reply joins the thread of the original comment", () => {
  assert.equal(replyThreadOf({ id: "reply", parentId: "thread" }), "thread");
});

test("a reply to a comment starts or joins that comment's thread", () => {
  assert.equal(replyThreadOf({ id: "thread", parentId: null }), "thread");
});

test("a comment can be sent once it has visible text within the limit", () => {
  assert.equal(canSendComment("gg"), true);
  assert.equal(canSendComment("   "), false);
  assert.equal(canSendComment("a".repeat(COMMENT_MAX_LENGTH)), true);
  assert.equal(canSendComment("a".repeat(COMMENT_MAX_LENGTH + 1)), false);
});

test("emoji count as one character each", () => {
  assert.equal(remainingCharacters("🔥🔥"), COMMENT_MAX_LENGTH - 2);
});

test("my new comment appears first", () => {
  const shown = [{ id: "a" }, { id: "b" }];
  assert.deepEqual(mergeComments(shown, [{ id: "mine" }], "prepend"), [{ id: "mine" }, { id: "a" }, { id: "b" }]);
});

test("loading more does not show a comment twice when my new one shifted the pages", () => {
  const shown = [{ id: "mine" }, { id: "a" }, { id: "b" }];
  assert.deepEqual(mergeComments(shown, [{ id: "b" }, { id: "c" }], "append"), [
    { id: "mine" },
    { id: "a" },
    { id: "b" },
    { id: "c" },
  ]);
});

test("deleting a comment also removes all its replies from the count", () => {
  assert.equal(commentsRemovedWith({ parentId: null, replies: 3 }), 4);
});

test("deleting a reply removes only that reply from the count", () => {
  assert.equal(commentsRemovedWith({ parentId: "thread", replies: 0 }), 1);
});
