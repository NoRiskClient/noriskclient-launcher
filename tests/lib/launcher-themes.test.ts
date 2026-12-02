import { test } from "node:test";
import assert from "node:assert/strict";
import { themeBackground, usableThemes } from "../../src/lib/launcher-themes.ts";
import type { LauncherTheme } from "../../src/types/launcherTheme.ts";

const theme = (overrides: Partial<LauncherTheme> = {}): LauncherTheme => ({
  id: "winter",
  name: "Winter",
  accent: "#4A90D9",
  background: { kind: "image", url: "https://cdn.norisk.gg/themes/winter.png" },
  effect: "snow",
  ...overrides,
});

test("a theme with a proper colour is offered", () => {
  assert.deepEqual(usableThemes([theme()]).map((t) => t.id), ["winter"]);
});

test("a theme whose colour is not #RRGGBB is left out instead of breaking the launcher colours", () => {
  for (const accent of ["red", "#fff", "4A90D9", "#4A90D9FF", ""]) {
    assert.equal(usableThemes([theme({ accent })]).length, 0, accent);
  }
});

test("image and video backgrounds from the web are shown", () => {
  assert.deepEqual(themeBackground(theme()), { url: "https://cdn.norisk.gg/themes/winter.png", type: "image" });
  assert.deepEqual(themeBackground(theme({ background: { kind: "video", url: "https://cdn.norisk.gg/a.mp4" } })), {
    url: "https://cdn.norisk.gg/a.mp4",
    type: "video",
  });
});

test("a background that is not a web address never reaches local files", () => {
  for (const url of ["C:\\Users\\me\\secret.png", "file:///C:/secret.png", "/etc/passwd", "http://cdn.norisk.gg/a.png"]) {
    assert.equal(themeBackground(theme({ background: { kind: "image", url } })), null, url);
  }
});

test("an unknown background kind shows nothing", () => {
  assert.equal(themeBackground(theme({ background: { kind: "shader", url: "https://cdn.norisk.gg/a" } })), null);
  assert.equal(themeBackground(null), null);
});
