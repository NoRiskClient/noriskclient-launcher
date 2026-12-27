import assert from "node:assert/strict";
import { test } from "node:test";
import { withoutBlocked } from "../../src/lib/blocked-content.ts";

const alex = "26a4fcde-de39-4ff0-8ea1-786582b7d8ee";
const steve = "8379a057-2419-4163-96f9-0612ef13ea32";
const posts = [{ id: 1, author: alex }, { id: 2, author: steve }];

test("posts of blocked players are hidden, however the uuid is written", () => {
  assert.deepEqual(withoutBlocked(posts, [{ userId: alex.replaceAll("-", "").toUpperCase() }]), [posts[1]]);
});

test("without a blocked player everything stays", () => {
  assert.equal(withoutBlocked(posts, []), posts);
});
