import { test } from "node:test";
import assert from "node:assert/strict";
import { ignoreFileDrops } from "../../src/lib/file-drops.ts";

function drag(type: string, types: string[], handled = false) {
  const page = new EventTarget();
  const dataTransfer = { types, dropEffect: "copy" };
  const event = Object.assign(new Event(type, { cancelable: true }), { dataTransfer });
  if (handled) page.addEventListener(type, (e) => e.preventDefault());
  ignoreFileDrops(page);
  page.dispatchEvent(event);
  return { blocked: event.defaultPrevented, dropEffect: dataTransfer.dropEffect };
}

test("a file nobody takes is refused instead of opened", () => {
  assert.deepEqual(drag("dragover", ["Files"]), { blocked: true, dropEffect: "none" });
  assert.deepEqual(drag("drop", ["Files"]), { blocked: true, dropEffect: "none" });
});

test("a place that takes the file keeps it", () => {
  assert.equal(drag("dragover", ["Files"], true).dropEffect, "copy");
});

test("dragging text stays as it is", () => {
  assert.deepEqual(drag("dragover", ["text/plain"]), { blocked: false, dropEffect: "copy" });
});
