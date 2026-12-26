import { test } from "node:test";
import assert from "node:assert/strict";
import { findJoins } from "../../src/components/clips/editor/joins.ts";
import { timeView } from "../../src/components/clips/editor/shared.ts";
import { shownBy, type Scene } from "../../src/components/clips/editor/stage.ts";
import type { ClipTransitionKind } from "../../src/services/clip-service.ts";

function scene(kind: ClipTransitionKind): Scene {
  const cuts = [{ startSeconds: 5, endSeconds: 8, transition: { kind, seconds: 1 } }];
  const view = timeView(cuts, 20, []);
  return {
    joins: findJoins(cuts, view, [], 0, 20, { from: 0, to: 20 }),
    view,
    zooms: [],
    effects: [],
    visible: { left: 0, top: 0, width: 1, height: 1 },
  };
}

test("the second picture is only seen while it is needed", () => {
  assert.equal(shownBy(scene("crossfade"), "spare", { spare: "off" }, 3).opacity, 0);
  assert.equal(shownBy(scene("crossfade"), "spare", { spare: "beside" }, 3).opacity, 0);
  assert.equal(shownBy(scene("crossfade"), "spare", { spare: "leading" }, 12).opacity, 1);
  assert.equal(shownBy(scene("crossfade"), "main", { spare: "beside" }, 3).opacity, 1);
});

test("the mix does not jump when the second picture takes over at the join", () => {
  const before = shownBy(scene("crossfade"), "spare", { spare: "beside" }, 4.999);
  const after = shownBy(scene("crossfade"), "spare", { spare: "leading" }, 8.001);
  assert.ok(Math.abs(before.opacity - after.opacity) < 0.01);
  assert.ok(Math.abs(before.opacity - 0.5) < 0.01);
  assert.equal(before.seconds, 8);
  assert.equal(after.seconds, 8.001);
});

test("the old picture keeps the look it had right before the cut", () => {
  const tail = shownBy(scene("crossfade"), "main", { spare: "leading" }, 8.2);
  assert.ok(tail.seconds < 5 && tail.seconds > 4.99);
});

test("through black needs no second picture", () => {
  const shown = shownBy(scene("black"), "spare", { spare: "off" }, 4.9);
  assert.equal(shown.paired, false);
  assert.equal(shown.opacity, 0);
});
