import { test } from "node:test";
import assert from "node:assert/strict";
import {
  EFFECTS,
  ageAt,
  chance,
  clearestMoment,
  grainAt,
  levelOf,
  shakeAt,
  tearAt,
  toneAt,
  windowWithin,
} from "../../src/components/clips/editor/looks.ts";
import type { ClipEffect, ClipEffectKind } from "../../src/services/clip-service.ts";

const effect = (kind: ClipEffectKind, strength = 1): ClipEffect => ({ kind, strength, startSeconds: 2, endSeconds: 4 });

test("the dice fall the same way as in the saved clip", () => {
  assert.equal(Math.round(chance(0, 1) * 1e6), 768275);
  assert.equal(Math.round(chance(7, 3) * 1e6), 622061);
  assert.equal(Math.round(chance(123456, 77) * 1e6), 181369);
});

test("a new effect is looked at where it can be seen", () => {
  assert.equal(clearestMoment(effect("mono"), 3), 3);
  assert.equal(clearestMoment(effect("mono"), 2), 2.2);
  assert.equal(clearestMoment(effect("mono"), 4), 2.2);
  assert.equal(clearestMoment(effect("flash"), 2), 2);
  assert.equal(clearestMoment(effect("flash"), 4), 2);
  for (const { kind } of EFFECTS) assert.ok(levelOf(effect(kind), clearestMoment(effect(kind), 1)) > 0.95);
});

test("effects ease in and out and do nothing outside their stretch", () => {
  for (const { kind } of EFFECTS) {
    assert.equal(levelOf(effect(kind), 1.99), 0);
    assert.equal(levelOf(effect(kind), 4), 0);
  }
  assert.equal(levelOf(effect("mono", 0.5), 3), 0.5);
  assert.ok(levelOf(effect("mono"), 2.1) > 0.4 && levelOf(effect("mono"), 2.1) < 0.6);
  assert.equal(levelOf(effect("flash"), 2), 1);
  assert.equal(levelOf(effect("flash"), 3), 0.25);
});

test("shaking never shows anything outside the picture", () => {
  const shaking = [effect("shake")];
  let moved = 0;
  for (let at = 2; at < 4; at += 1 / 240) {
    const window = shakeAt(shaking, at);
    if (!window) continue;
    assert.ok(window.left >= -1e-9 && window.top >= -1e-9);
    assert.ok(window.left + window.size <= 1 + 1e-9 && window.top + window.size <= 1 + 1e-9);
    const zoomed = windowWithin(window, { left: 0.5, top: 0.5, size: 0.5 });
    assert.ok(zoomed.left >= 0.5 - 1e-9 && zoomed.left + zoomed.size <= 1 + 1e-9);
    moved = Math.max(moved, window.left);
  }
  assert.ok(moved > 0.05);
  assert.equal(shakeAt(shaking, 1), null);
  assert.deepEqual(shakeAt(shaking, 3.21), shakeAt(shaking, 3.21));
});

test("colours stay untouched without a colour effect", () => {
  assert.deepEqual(toneAt([effect("shake")], 3), { filter: "", tints: [0, 0, 0, 0] });
  assert.match(toneAt([effect("mono")], 3).filter, /^saturate\(0\.0000\)/);
  assert.ok(toneAt([effect("warm")], 3).tints[0] > 0.2);
});

test("the glitch and the old film repeat exactly", () => {
  const tear = tearAt([effect("glitch")], 3);
  assert.ok(tear && Math.abs(tear.split) <= 0.012);
  assert.deepEqual(tear, tearAt([effect("glitch")], 3));
  assert.equal(tearAt([effect("glitch")], 5), null);
  assert.ok(ageAt([effect("film")], 3));
  for (let cell = 0; cell < 128 * 128; cell++) assert.ok(Math.abs(grainAt(cell)) <= 128);
});
