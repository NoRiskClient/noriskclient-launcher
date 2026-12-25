import { test } from "node:test";
import assert from "node:assert/strict";
import { acceptImages, bytesToBase64, imageBox, MAX_CHAT_IMAGES } from "../../src/lib/chat-images.ts";

const file = (type: string) => ({ type });

test("only png, jpeg and webp images are accepted, videos are dropped", () => {
  const accepted = acceptImages([], [file("image/png"), file("video/mp4"), file("image/gif"), file("image/webp")]);
  assert.deepEqual(accepted.map((f) => f.type), ["image/png", "image/webp"]);
});

test("at most four images are kept", () => {
  const accepted = acceptImages([file("image/png"), file("image/png")], Array.from({ length: 5 }, () => file("image/jpeg")));
  assert.equal(accepted.length, MAX_CHAT_IMAGES);
});

test("large images are scaled down keeping their aspect ratio", () => {
  assert.deepEqual(imageBox(1600, 800, 320), { width: 320, height: 160 });
  assert.deepEqual(imageBox(100, 50, 320), { width: 100, height: 50 });
  assert.deepEqual(imageBox(0, 0, 320), { width: 320, height: 320 });
});

test("bytes are base64 encoded", () => {
  assert.equal(bytesToBase64(new Uint8Array([104, 105])), "aGk=");
  assert.equal(bytesToBase64(new Uint8Array(70000)).length, Math.ceil(70000 / 3) * 4);
});
