import { test } from "node:test";
import assert from "node:assert/strict";
import { createImageRequests } from "../../src/lib/mcreal-image-requests.ts";

const counting = (blurred: boolean) => {
  let calls = 0;
  const fetch = async (postId: string, slot: string) => {
    calls += 1;
    return { path: `${postId}_${slot}`, blurred };
  };
  return { fetch, calls: () => calls };
};

test("a clear image is fetched once however often it is shown", async () => {
  const source = counting(false);
  const images = createImageRequests(source.fetch);
  await Promise.all([images.get("a", "primary"), images.get("a", "primary"), images.get("a", "primary")]);
  assert.equal(source.calls(), 1);
});

test("a blurred image is asked for again so the clear one can arrive", async () => {
  const source = counting(true);
  const images = createImageRequests(source.fetch);
  await images.get("a", "primary");
  await images.get("a", "primary");
  assert.equal(source.calls(), 2);
});

test("each slot of a post is its own image", async () => {
  const source = counting(false);
  const images = createImageRequests(source.fetch);
  await images.get("a", "primary");
  await images.get("a", "secondary");
  assert.equal(source.calls(), 2);
});

test("a failed image can be tried again", async () => {
  let calls = 0;
  const images = createImageRequests(async () => {
    calls += 1;
    if (calls === 1) throw new Error("offline");
    return { path: "a", blurred: false };
  });
  await assert.rejects(images.get("a", "primary"));
  assert.deepEqual(await images.get("a", "primary"), { path: "a", blurred: false });
});
