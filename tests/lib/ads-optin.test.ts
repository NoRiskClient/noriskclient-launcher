import { test } from "node:test";
import assert from "node:assert/strict";
import {
  acceptAds,
  declineAds,
  DIALOG_MIN_LAUNCHER_STARTS,
  ESTABLISHED_USER_MS,
  launcherStartsFor,
  storedConsentFollowUp,
  REMINDER_MAX_VIEWS,
  REMINDER_STEPS_DAYS,
  REMINDER_VISIT_GAP_MS,
  reminderIgnored,
  seeReminder,
  shouldRemindAboutAds,
  shouldShowAdDialog,
} from "../../src/lib/ads-optin.ts";

const DAY = 24 * 60 * 60 * 1000;
const now = 1_800_000_000_000;
const middle = () => 0.5;

test("a new user is left alone for the first launcher starts", () => {
  for (let start = 1; start < DIALOG_MIN_LAUNCHER_STARTS; start++) assert.equal(shouldShowAdDialog(null, start), false);
});

test("a user who never decided gets the dialog from the third launcher start", () => {
  assert.equal(shouldShowAdDialog(null, DIALOG_MIN_LAUNCHER_STARTS), true);
  assert.equal(shouldShowAdDialog(null, DIALOG_MIN_LAUNCHER_STARTS + 5), true);
});

test("a user who already decided never gets the dialog again", () => {
  assert.equal(shouldShowAdDialog(acceptAds(now), 99), false);
  assert.equal(shouldShowAdDialog(declineAds(null, now, middle), 99), false);
});

test("a user who never decided gets no reminder", () => {
  assert.equal(shouldRemindAboutAds(null, now), false);
});

test("a user who turned ads on is never reminded", () => {
  assert.equal(shouldRemindAboutAds(acceptAds(now), now + 1000 * DAY), false);
});

test("reminders come after 7, 14 and 30 days and then start over", () => {
  let record = declineAds(null, now, middle);
  let at = now;
  for (const days of [...REMINDER_STEPS_DAYS, ...REMINDER_STEPS_DAYS]) {
    assert.equal(record.nextAskAt, at + days * DAY);
    assert.equal(shouldRemindAboutAds(record, at + days * DAY - 1), false);
    assert.equal(shouldRemindAboutAds(record, at + days * DAY), true);
    at += days * DAY;
    record = declineAds(record, at, middle);
  }
});

test("each reminder lands within a quarter of its step", () => {
  for (const random of [0, 0.999999]) {
    const record = declineAds(null, now, () => random);
    const days = (record.nextAskAt! - now) / DAY;
    assert.ok(days >= 7 * 0.75 && days <= 7 * 1.25, `${days} days is outside the first step`);
  }
});

test("a reminder stays for a few visits and then counts as a no", () => {
  let record = declineAds(null, now, middle);
  let at = record.nextAskAt!;
  for (let visit = 0; visit < REMINDER_MAX_VIEWS; visit++) {
    assert.equal(shouldRemindAboutAds(record, at), true);
    record = seeReminder(record, at);
    at += REMINDER_VISIT_GAP_MS;
  }
  assert.equal(shouldRemindAboutAds(record, at), false);
  assert.equal(reminderIgnored(record, at), true);
});

test("coming back within a few hours is the same visit", () => {
  let record = declineAds(null, now, middle);
  const due = record.nextAskAt!;
  for (let focus = 0; focus < 10; focus++) record = seeReminder(record, due + focus * 60_000);
  assert.equal(record.reminderViews, 1);
});

test("the last visit keeps showing the reminder until the visit is over", () => {
  let record = declineAds(null, now, middle);
  let at = record.nextAskAt!;
  for (let visit = 0; visit < REMINDER_MAX_VIEWS; visit++) {
    record = seeReminder(record, at);
    if (visit < REMINDER_MAX_VIEWS - 1) at += REMINDER_VISIT_GAP_MS;
  }
  assert.equal(shouldRemindAboutAds(record, at + 60_000), true);
  assert.equal(reminderIgnored(record, at + 60_000), false);
});

test("an ignored reminder counts as a no and schedules the next step", () => {
  let record = declineAds(null, now, middle);
  let at = record.nextAskAt!;
  for (let visit = 0; visit < REMINDER_MAX_VIEWS; visit++) {
    record = seeReminder(record, at);
    at += REMINDER_VISIT_GAP_MS;
  }
  const next = declineAds(record, at, middle);
  assert.equal(next.nextAskAt, at + 14 * DAY);
  assert.equal(next.reminderViews, 0);
});

test("turning ads on starts the reminder cycle over", () => {
  const declined = declineAds(declineAds(null, now, middle), now, middle);
  const accepted = acceptAds(now);
  assert.equal(accepted.declines, 0);
  assert.equal(declineAds(accepted, now, middle).nextAskAt, now + 7 * DAY);
  assert.equal(declined.declines, 2);
});

test("an answer that matches the stored consent needs nothing more", () => {
  assert.equal(storedConsentFollowUp("accept", true), "done");
  assert.equal(storedConsentFollowUp("reject", false), "done");
});

test("an answer that differs from the stored consent is applied", () => {
  assert.equal(storedConsentFollowUp("accept", false), "apply");
  assert.equal(storedConsentFollowUp("reject", true), "apply");
});

test("without a known consent the answer waits for the ad page to ask", () => {
  assert.equal(storedConsentFollowUp("accept", null), "wait");
});

test("someone who used the launcher for a while is not treated as new", () => {
  assert.equal(launcherStartsFor(1, now - ESTABLISHED_USER_MS, now), DIALOG_MIN_LAUNCHER_STARTS);
});

test("a fresh install keeps counting its own starts", () => {
  assert.equal(launcherStartsFor(1, now - 60_000, now), 1);
  assert.equal(launcherStartsFor(1, null, now), 1);
});

test("an established user never loses starts they already have", () => {
  assert.equal(launcherStartsFor(7, now - ESTABLISHED_USER_MS * 10, now), 7);
});
