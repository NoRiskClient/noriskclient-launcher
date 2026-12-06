export type AdsChoice = "on" | "off";

export interface AdsChoiceRecord {
  choice: AdsChoice;
  decidedAt: number;
  declines: number;
  nextAskAt: number | null;
  reminderViews: number;
  lastViewAt: number | null;
}

export const REMINDER_STEPS_DAYS = [7, 14, 30];
export const REMINDER_JITTER = 0.25;
export const REMINDER_MAX_VIEWS = 3;
export const REMINDER_VISIT_GAP_MS = 3 * 60 * 60 * 1000;

const DAY = 24 * 60 * 60 * 1000;

export const DIALOG_MIN_LAUNCHER_STARTS = 3;
export const ESTABLISHED_USER_MS = 7 * 24 * 60 * 60 * 1000;

export function launcherStartsFor(counted: number, usedSince: number | null, now: number): number {
  const established = usedSince !== null && now - usedSince >= ESTABLISHED_USER_MS;
  return established ? Math.max(counted, DIALOG_MIN_LAUNCHER_STARTS) : counted;
}

export function shouldShowAdDialog(record: AdsChoiceRecord | null, launcherStarts: number): boolean {
  return record === null && launcherStarts >= DIALOG_MIN_LAUNCHER_STARTS;
}

export function acceptAds(now: number): AdsChoiceRecord {
  return { choice: "on", decidedAt: now, declines: 0, nextAskAt: null, reminderViews: 0, lastViewAt: null };
}

export function declineAds(previous: AdsChoiceRecord | null, now: number, random: () => number = Math.random): AdsChoiceRecord {
  const declines = previous?.choice === "off" ? previous.declines + 1 : 1;
  const days = REMINDER_STEPS_DAYS[(declines - 1) % REMINDER_STEPS_DAYS.length];
  const jitter = 1 + (random() * 2 - 1) * REMINDER_JITTER;
  return { choice: "off", decidedAt: now, declines, nextAskAt: now + Math.round(days * DAY * jitter), reminderViews: 0, lastViewAt: null };
}

function reminderDue(record: AdsChoiceRecord | null, now: number): record is AdsChoiceRecord {
  return record?.choice === "off" && record.nextAskAt !== null && now >= record.nextAskAt;
}

function inVisit(record: AdsChoiceRecord, now: number): boolean {
  return record.lastViewAt !== null && now - record.lastViewAt < REMINDER_VISIT_GAP_MS;
}

export function shouldRemindAboutAds(record: AdsChoiceRecord | null, now: number): boolean {
  return reminderDue(record, now) && (record.reminderViews < REMINDER_MAX_VIEWS || inVisit(record, now));
}

export function reminderIgnored(record: AdsChoiceRecord | null, now: number): boolean {
  return reminderDue(record, now) && record.reminderViews >= REMINDER_MAX_VIEWS && !inVisit(record, now);
}

export function seeReminder(record: AdsChoiceRecord, now: number): AdsChoiceRecord {
  if (inVisit(record, now)) return record;
  return { ...record, reminderViews: record.reminderViews + 1, lastViewAt: now };
}

export function storedConsentFollowUp(answer: "accept" | "reject", personalized: boolean | null): "done" | "apply" | "wait" {
  if (personalized === null) return "wait";
  return (answer === "accept") === personalized ? "done" : "apply";
}

export function adsChoiceAnalyticsValue(record: AdsChoiceRecord | null): AdsChoice | "undecided" {
  return record?.choice ?? "undecided";
}
