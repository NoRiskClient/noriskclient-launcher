import { test } from "node:test";
import assert from "node:assert/strict";
import { createLatestRequestGuard, freshenFeed, mergeFeedPage, opensOnDiscovery } from "../../src/lib/mcreal-feed.ts";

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

test("coming back to the app updates the posts in place without moving them", () => {
  const shown = [{ id: "a", likes: 1 }, { id: "b", likes: 1 }, { id: "c", likes: 1 }];
  const fresh = [{ id: "new", likes: 0 }, { id: "a", likes: 5 }, { id: "b", likes: 2 }];
  assert.deepEqual(freshenFeed(shown, fresh), [{ id: "a", likes: 5 }, { id: "b", likes: 2 }, { id: "c", likes: 1 }]);
});

test("coming back to an empty feed shows the fresh posts", () => {
  assert.deepEqual(freshenFeed([], [post("a"), post("b")]), [post("a"), post("b")]);
});
