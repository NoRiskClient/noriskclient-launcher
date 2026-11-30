import { test } from "node:test";
import assert from "node:assert/strict";
import { createLatestRequestGuard, mergeFeedPage, opensOnDiscovery } from "../../src/lib/mcreal-feed.ts";

const post = (id: string) => ({ id });

test("the first page replaces whatever was shown before", () => {
  assert.deepEqual(mergeFeedPage([post("a"), post("b")], [post("c")], true), [post("c")]);
});

test("a further page is appended below the posts already shown", () => {
  assert.deepEqual(mergeFeedPage([post("a")], [post("b"), post("c")], false), [post("a"), post("b"), post("c")]);
});

test("a post that moved to the next page while scrolling is not shown twice", () => {
  assert.deepEqual(mergeFeedPage([post("a"), post("b")], [post("b"), post("c")], false), [
    post("a"),
    post("b"),
    post("c"),
  ]);
});

test("only the most recent request may update the feed", () => {
  const guard = createLatestRequestGuard();
  const friendsRequest = guard.begin();
  const discoveryRequest = guard.begin();
  assert.equal(guard.isCurrent(friendsRequest), false);
  assert.equal(guard.isCurrent(discoveryRequest), true);
});

test("an empty friends feed opens discovery when the user did not pick a tab", () => {
  assert.equal(opensOnDiscovery({ feed: "friends", chosenByUser: false, firstPageEmpty: true }), true);
});

test("a feed the user picked stays open even when it is empty", () => {
  assert.equal(opensOnDiscovery({ feed: "friends", chosenByUser: true, firstPageEmpty: true }), false);
});

test("a friends feed with posts stays open", () => {
  assert.equal(opensOnDiscovery({ feed: "friends", chosenByUser: false, firstPageEmpty: false }), false);
});

test("other empty feeds do not jump anywhere", () => {
  assert.equal(opensOnDiscovery({ feed: "partners", chosenByUser: false, firstPageEmpty: true }), false);
});
