import { create } from "zustand";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  onAdConsentMode,
  onAdStatusChanged,
  getAdStatus,
  getAdsChoice,
  onAdsChoiceChanged,
  setAdsChoice,
  resetAdsChoice,
  forgetAdConsent,
  getLauncherUsedSince,
  refreshAds,
  showAdConsent,
  AD_SLOTS,
  MAIN_AD_SLOT,
  answerAdConsent,
  type AdConsentAnswer,
  type AdConsentMode,
  type AdSize,
} from "../services/ads-service";
import { onFeatureFlagsUpdated } from "../services/feature-flags-service";
import { log } from "../utils/logging-utils";
import { isMobile } from "../lib/platform";
import { readStored, writeStored } from "../utils/local-storage";
import { dropEnded, nextResume, pauseSlots, readPauses, resumeAll, resumeSlot, type AdPauses } from "../lib/ads-pause";
import {
  acceptAds,
  declineAds,
  DIALOG_MIN_LAUNCHER_STARTS,
  launcherStartsFor,
  reminderIgnored,
  seeReminder,
  shouldRemindAboutAds,
  storedConsentFollowUp,
  type AdsChoice,
  type AdsChoiceRecord,
} from "../lib/ads-optin";

const isMainWindow = getCurrentWindow().label === "main";

export type AdOptInStep = "ask" | "consent";

const LAUNCHER_STARTS_KEY = "nrc.launcherStarts";
const COUNTED_SESSION_KEY = "nrc.launcherStartCounted";

function countLauncherStart(): number {
  const starts = readStored(LAUNCHER_STARTS_KEY, (raw) => Math.max(0, Number(raw) || 0), 0);
  if (!isMainWindow) return starts;
  try {
    if (sessionStorage.getItem(COUNTED_SESSION_KEY)) return starts;
    sessionStorage.setItem(COUNTED_SESSION_KEY, "1");
  } catch {
    return starts;
  }
  writeStored(LAUNCHER_STARTS_KEY, String(starts + 1));
  return starts + 1;
}

const PAUSE_KEY = "nrc.ads.pausedUntil";
const PLUS_SEES_ADS_KEY = "nrc.ads.plusSeesAds";
const readPlusSeesAds = () => readStored(PLUS_SEES_ADS_KEY, (raw) => raw === "1", false);
const SLOTS_KEY = "nrc.ads.lastSlots";

const readLastSlots = (): Record<string, AdSize> =>
  readStored(
    SLOTS_KEY,
    (raw) => {
      const value = JSON.parse(raw ?? "{}");
      return value && typeof value === "object" ? value : {};
    },
    {},
  );

const writeLastSlots = (slots: Record<string, AdSize>) =>
  writeStored(SLOTS_KEY, Object.keys(slots).length > 0 ? JSON.stringify(slots) : null);

const readStoredPauses = () => readStored(PAUSE_KEY, (raw) => readPauses(raw, Date.now(), AD_SLOTS), {});

const writePauses = (pauses: AdPauses) =>
  writeStored(PAUSE_KEY, Object.keys(pauses).length > 0 ? JSON.stringify(pauses) : null);

const lastSlots = readLastSlots();

let resumeTimer: ReturnType<typeof setTimeout> | undefined;
let pendingConsentTimer: ReturnType<typeof setTimeout> | undefined;
const PENDING_CONSENT_MS = 60_000;
const PROMPT_GRACE_MS = 3_000;

interface LauncherAdsState {
  active: boolean;
  synced: boolean;
  pauses: AdPauses;
  plusSeesAds: boolean;
  noriskPlus: boolean;
  setPlusSeesAds: (on: boolean) => void;
  resumeSlot: (slot: string) => void;
  record: AdsChoiceRecord | null;
  launcherStarts: number;
  startsChecked: boolean;
  choiceLoaded: boolean;
  choose: (choice: AdsChoice) => void;
  noteVisit: () => void;
  resetChoice: () => Promise<void>;
  pendingConsent: AdConsentAnswer | null;
  optInStep: AdOptInStep | null;
  setOptInStep: (step: AdOptInStep | null) => void;
  answerConsentWhenAsked: (answer: AdConsentAnswer) => void;
  pause: (slots: readonly string[], until: number) => void;
  resume: () => void;
  slots: Record<string, AdSize>;
  consent: AdConsentMode;
  refresh: () => Promise<void>;
  openConsent: () => void;
}

export const useLauncherAdsStore = create<LauncherAdsState>((set, get) => ({
  active: !isMobile && Object.keys(lastSlots).length > 0,
  synced: false,
  pauses: readStoredPauses(),
  noriskPlus: false,
  plusSeesAds: readPlusSeesAds(),
  setPlusSeesAds: (plusSeesAds) => {
    writeStored(PLUS_SEES_ADS_KEY, plusSeesAds ? "1" : null);
    set({ plusSeesAds });
    void get().refresh();
  },
  resumeSlot: (slot) => applyPauses(resumeSlot(get().pauses, slot)),
  record: null,
  launcherStarts: countLauncherStart(),
  startsChecked: false,
  choiceLoaded: false,
  choose: (choice) => {
    const now = Date.now();
    saveRecord(choice === "on" ? acceptAds(now) : declineAds(get().record, now));
    if (choice === "on") get().resume();
    set({ optInStep: choice === "on" ? "consent" : null });
  },
  noteVisit: () => {
    const { record, active, slots } = get();
    if (!active || !slots[MAIN_AD_SLOT]) return;
    const now = Date.now();
    if (reminderIgnored(record, now)) {
      saveRecord(declineAds(record, now));
      return;
    }
    if (!shouldRemindAboutAds(record, now)) return;
    const seen = seeReminder(record!, now);
    if (seen !== record) saveRecord(seen);
  },
  resetChoice: async () => {
    await resetAdsChoice();
    get().resume();
    clearTimeout(pendingConsentTimer);
    writeStored(LAUNCHER_STARTS_KEY, String(DIALOG_MIN_LAUNCHER_STARTS));
    set({ record: null, choiceLoaded: true, optInStep: null, pendingConsent: null, launcherStarts: DIALOG_MIN_LAUNCHER_STARTS });
    await forgetAdConsent().catch((error) => log("warn", `Failed to clear the stored ad consent: ${error}`));
  },
  pendingConsent: null,
  optInStep: null,
  setOptInStep: (optInStep) => set({ optInStep }),
  answerConsentWhenAsked: (answer) => {
    clearTimeout(pendingConsentTimer);
    if (answer === "customize") {
      set({ pendingConsent: null });
      get().openConsent();
      return;
    }
    if (get().consent === "prompt") {
      set({ pendingConsent: null });
      answerAdConsent(answer).catch((error) => log("error", `Failed to answer the ad privacy prompt: ${error}`));
      return;
    }
    set({ pendingConsent: answer });
    pendingConsentTimer = setTimeout(() => set({ pendingConsent: null }), PENDING_CONSENT_MS);
    void settleStoredConsent();
  },
  pause: (slots, until) => {
    applyPauses(pauseSlots(get().pauses, slots, until));
  },
  resume: () => {
    applyPauses(resumeAll());
  },
  slots: lastSlots,
  consent: "closed",
  refresh: async () => {
    if (isMobile) return;
    try {
      const slots = await refreshAds(readPlusSeesAds());
      const active = Object.keys(slots).length > 0;
      const status = await getAdStatus();
      writeLastSlots(slots);
      set({ active, slots, consent: active ? status.consent : "closed", noriskPlus: status.noriskPlus === true, synced: true });
    } catch (error) {
      log("error", `Failed to update launcher ads: ${error}`);
      writeLastSlots({});
      set({ active: false, slots: {}, consent: "closed", synced: true });
    }
  },
  openConsent: () => {
    showAdConsent().catch((error) => log("error", `Failed to open the ad privacy dialog: ${error}`));
  },
}));

function showPauses(pauses: AdPauses) {
  useLauncherAdsStore.setState({ pauses });
  clearTimeout(resumeTimer);
  const next = nextResume(pauses, Date.now());
  if (next === null) return;
  resumeTimer = setTimeout(
    () => showPauses(dropEnded(useLauncherAdsStore.getState().pauses, Date.now())),
    Math.min(next - Date.now(), 2_147_483_647),
  );
}

function applyPauses(pauses: AdPauses) {
  writePauses(pauses);
  showPauses(pauses);
}

showPauses(useLauncherAdsStore.getState().pauses);

function applyRecord(record: AdsChoiceRecord | null) {
  useLauncherAdsStore.setState({ record, choiceLoaded: true });
}

function saveRecord(record: AdsChoiceRecord) {
  applyRecord(record);
  setAdsChoice(record).catch((error) => log("error", `Failed to save the ads choice: ${error}`));
}

getAdsChoice()
  .then((record) => {
    if (useLauncherAdsStore.getState().choiceLoaded) return;
    applyRecord(record);
    useLauncherAdsStore.getState().noteVisit();
  })
  .catch((error) => {
    log("error", `Failed to load the ads choice: ${error}`);
    useLauncherAdsStore.setState({ choiceLoaded: true });
  });

getLauncherUsedSince()
  .then((usedSince) => {
    const counted = useLauncherAdsStore.getState().launcherStarts;
    const launcherStarts = launcherStartsFor(counted, usedSince, Date.now());
    if (launcherStarts !== counted) writeStored(LAUNCHER_STARTS_KEY, String(launcherStarts));
    useLauncherAdsStore.setState({ launcherStarts, startsChecked: true });
  })
  .catch((error) => {
    log("warn", `Failed to read since when the launcher is used: ${error}`);
    useLauncherAdsStore.setState({ startsChecked: true });
  });

void onFeatureFlagsUpdated(() => useLauncherAdsStore.getState().refresh());

const syncStoredPauses = () => showPauses(readStoredPauses());

window.addEventListener("storage", (event) => {
  if (event.key === PAUSE_KEY) syncStoredPauses();
  if (event.key === PLUS_SEES_ADS_KEY) {
    useLauncherAdsStore.setState({ plusSeesAds: event.newValue === "1" });
    void useLauncherAdsStore.getState().refresh();
  }
});
window.addEventListener("focus", syncStoredPauses);
async function settleStoredConsent() {
  const { pendingConsent, consent } = useLauncherAdsStore.getState();
  if (!pendingConsent || pendingConsent === "customize" || consent === "prompt") return;
  try {
    const { personalized } = await getAdStatus();
    if (useLauncherAdsStore.getState().pendingConsent !== pendingConsent) return;
    const followUp = storedConsentFollowUp(pendingConsent, personalized);
    if (followUp === "wait") return;
    clearTimeout(pendingConsentTimer);
    useLauncherAdsStore.setState({ pendingConsent: null });
    if (followUp === "apply") {
      answerAdConsent(pendingConsent).catch((error) => log("error", `Failed to apply the ad privacy answer: ${error}`));
    }
  } catch (error) {
    log("error", `Failed to check the stored ad consent: ${error}`);
  }
}

void onAdStatusChanged(() => setTimeout(() => void settleStoredConsent(), PROMPT_GRACE_MS));

void onAdConsentMode((consent) => {
  const pending = useLauncherAdsStore.getState().pendingConsent;
  if (consent === "prompt" && pending) {
    clearTimeout(pendingConsentTimer);
    useLauncherAdsStore.setState({ consent, pendingConsent: null });
    answerAdConsent(pending).catch((error) => log("error", `Failed to answer the ad privacy prompt: ${error}`));
    return;
  }
  useLauncherAdsStore.setState(
    consent === "prompt" && isMainWindow && useLauncherAdsStore.getState().record?.choice === "on"
      ? { consent, optInStep: "consent" }
      : { consent },
  );
});
void onAdsChoiceChanged(applyRecord);

if (isMainWindow) {
  const noteVisitWhenShown = () => {
    if (document.visibilityState === "visible") useLauncherAdsStore.getState().noteVisit();
  };
  window.addEventListener("focus", noteVisitWhenShown);
  document.addEventListener("visibilitychange", noteVisitWhenShown);
}
