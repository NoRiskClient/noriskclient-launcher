import { test } from "node:test";
import assert from "node:assert/strict";
import { adsChoiceAnalyticsValue, type AdsChoiceRecord } from "../../src/lib/ads-optin.ts";

const record = (choice: AdsChoiceRecord["choice"]): AdsChoiceRecord => ({
  choice,
  decidedAt: 1,
  declines: 0,
  nextAskAt: null,
  reminderViews: 0,
  lastViewAt: null,
});

test("reports undecided when the user never answered the ads dialog", () => {
  assert.equal(adsChoiceAnalyticsValue(null), "undecided");
});

test("reports the stored ads choice", () => {
  assert.equal(adsChoiceAnalyticsValue(record("on")), "on");
  assert.equal(adsChoiceAnalyticsValue(record("off")), "off");
});
