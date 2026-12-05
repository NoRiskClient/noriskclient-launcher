import { test } from "node:test";
import assert from "node:assert/strict";
import { nextVote, score, withVote } from "../../src/lib/mcreal-votes.ts";

test("liking something not yet voted on likes it", () => {
  assert.equal(nextVote(null, "up"), true);
});

test("liking something already liked takes the like back", () => {
  assert.equal(nextVote(true, "up"), null);
});

test("disliking something liked turns it into a dislike", () => {
  assert.equal(nextVote(true, "down"), false);
});

test("disliking something already disliked takes the dislike back", () => {
  assert.equal(nextVote(false, "down"), null);
});

test("a new like adds to the likes", () => {
  assert.deepEqual(withVote({ likes: 2, dislikes: 1, myVote: null }, true), { likes: 3, dislikes: 1, myVote: true });
});

test("switching from like to dislike moves one vote across", () => {
  assert.deepEqual(withVote({ likes: 3, dislikes: 1, myVote: true }, false), { likes: 2, dislikes: 2, myVote: false });
});

test("taking a dislike back removes it", () => {
  assert.deepEqual(withVote({ likes: 3, dislikes: 2, myVote: false }, null), { likes: 3, dislikes: 1, myVote: null });
});

test("the score is likes minus dislikes", () => {
  assert.equal(score({ likes: 3, dislikes: 5 }), -2);
});
