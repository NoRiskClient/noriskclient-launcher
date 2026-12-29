import assert from "node:assert/strict";
import { test } from "node:test";

import { isImageFile } from "../../src/lib/image-files.ts";

test("recognises images whatever the case of the extension", () => {
  for (const name of ["icon.png", "2026-12-25_13.02.11.PNG", "photo.jpeg", "photo.jpg", "skin.webp", "loop.gif"]) {
    assert.equal(isImageFile(name), true, name);
  }
});

test("leaves other files alone", () => {
  for (const name of ["options.txt", "png", "png.zip", "icon.png.disabled", "mod.jar", ""]) {
    assert.equal(isImageFile(name), false, name);
  }
});
