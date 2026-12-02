import { test } from "node:test";
import assert from "node:assert/strict";
import { createSnowflakes, snowflakeCount } from "../../src/features/snow-effect/snowflakes.ts";

const fixed = (value: number) => () => value;

test("higher quality settings show more snow", () => {
  assert.ok(snowflakeCount("low", false) < snowflakeCount("medium", false));
  assert.ok(snowflakeCount("medium", false) < snowflakeCount("high", false));
});

test("phones show less snow than computers at the same quality", () => {
  for (const quality of ["low", "medium", "high"] as const) {
    assert.ok(snowflakeCount(quality, true) < snowflakeCount(quality, false));
  }
});

test("snow is already falling everywhere when it appears instead of starting at the top", () => {
  const flakes = createSnowflakes(50, Math.random);
  assert.ok(flakes.every((flake) => flake.delay <= 0 && -flake.delay < flake.duration));
});

test("every flake stays inside the screen width and has a visible size", () => {
  const flakes = createSnowflakes(50, Math.random);
  assert.ok(flakes.every((flake) => flake.x >= 0 && flake.x <= 100));
  assert.ok(flakes.every((flake) => flake.size >= 10 && flake.size <= 34));
  assert.ok(flakes.every((flake) => flake.opacity > 0 && flake.opacity <= 1));
});

test("the same random source gives the same snow", () => {
  assert.deepEqual(createSnowflakes(3, fixed(0.5)), createSnowflakes(3, fixed(0.5)));
});

test("a flake that falls slower also sways slower", () => {
  const [slow] = createSnowflakes(1, fixed(1));
  const [fast] = createSnowflakes(1, fixed(0));
  assert.ok(slow.duration > fast.duration);
  assert.ok(slow.swayDuration > fast.swayDuration);
});
