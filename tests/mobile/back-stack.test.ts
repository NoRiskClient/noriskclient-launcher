import { test } from "node:test";
import assert from "node:assert/strict";
import { createBackStack } from "../../src/mobile/back-stack.ts";

test("back closes the most recently opened layer first", () => {
  const stack = createBackStack();
  const closed: string[] = [];
  stack.push(() => closed.push("tab"));
  stack.push(() => closed.push("chat"));
  stack.push(() => closed.push("sheet"));
  assert.equal(stack.back(), true);
  assert.deepEqual(closed, ["sheet"]);
});

test("a layer that closed is skipped by the next back", () => {
  const stack = createBackStack();
  const closed: string[] = [];
  stack.push(() => closed.push("chat"));
  const removeSheet = stack.push(() => closed.push("sheet"));
  removeSheet();
  stack.back();
  assert.deepEqual(closed, ["chat"]);
});

test("back with nothing open leaves the app to the system", () => {
  const stack = createBackStack();
  assert.equal(stack.back(), false);
  const remove = stack.push(() => {});
  remove();
  assert.equal(stack.back(), false);
});

test("listeners hear when the first layer opens and the last one closes", () => {
  const stack = createBackStack();
  const seen: boolean[] = [];
  stack.subscribe((hasLayers) => seen.push(hasLayers));
  const removeChat = stack.push(() => {});
  const removeSheet = stack.push(() => {});
  removeSheet();
  removeChat();
  assert.deepEqual(seen, [true, false]);
});
