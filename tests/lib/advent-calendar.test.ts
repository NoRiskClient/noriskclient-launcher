import { test } from "node:test";
import assert from "node:assert/strict";
import { adventCalendarUrl } from "../../src/lib/advent-calendar.ts";

test("opens the german shop page for german players", () => {
  assert.equal(adventCalendarUrl("de"), "https://norisk.gg/de/shop/winter-cabin");
  assert.equal(adventCalendarUrl("de_de"), "https://norisk.gg/de/shop/winter-cabin");
});

test("opens the english shop page for everyone else", () => {
  assert.equal(adventCalendarUrl("en"), "https://norisk.gg/shop/winter-cabin");
  assert.equal(adventCalendarUrl("pl"), "https://norisk.gg/shop/winter-cabin");
  assert.equal(adventCalendarUrl(undefined), "https://norisk.gg/shop/winter-cabin");
});
