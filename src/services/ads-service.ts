import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { AdsChoiceRecord } from "../lib/ads-optin";

export const MAIN_AD_SLOT = "play-news";
export const FRIENDS_AD_SLOT = "friends-rail";
export const LOG_AD_SLOT = "log-rail";
export const CHAT_AD_SLOT = "chat-rail";
export const AD_SLOTS = [MAIN_AD_SLOT, FRIENDS_AD_SLOT, LOG_AD_SLOT, CHAT_AD_SLOT] as const;

export interface AdRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface AdSize {
  width: number;
  height: number;
}

export const refreshAds = (plusSeesAds: boolean) => invoke<Record<string, AdSize>>("ads_refresh", { plusSeesAds });

export const setAdBounds = (slot: string, rect: AdRect) =>
  invoke<void>("ads_set_bounds", { slot, rect });

export const hideAd = (slot: string) => invoke<void>("ads_hide", { slot });

export const coverAd = (slot: string) => invoke<void>("ads_cover", { slot });

export const showAdConsent = () => invoke<void>("ads_show_consent");

export interface AdStatus {
  personalized: boolean | null;
  consent: AdConsentMode;
  noriskPlus: boolean | null;
}

export const getAdStatus = () => invoke<AdStatus>("ads_status");

export const onAdStatusChanged = (handler: () => void) => listen("ads_status_changed", handler);

export type AdConsentMode = "closed" | "prompt" | "dialog";

export type AdConsentAnswer = "accept" | "reject" | "customize";

export const onAdConsentMode = (handler: (mode: AdConsentMode) => void) =>
  listen<AdConsentMode>("ads_consent_mode", (event) => handler(event.payload));

export const answerAdConsent = (action: AdConsentAnswer) => invoke<void>("ads_consent_action", { action });

export const getAdsChoice = () => invoke<AdsChoiceRecord | null>("get_ads_choice");

export const setAdsChoice = (record: AdsChoiceRecord) => invoke<AdsChoiceRecord>("set_ads_choice", { record });

export const resetAdsChoice = () => invoke<void>("reset_ads_choice");

export const getLauncherUsedSince = () => invoke<number | null>("launcher_used_since");

export const forgetAdConsent = () => invoke<void>("ads_forget_consent");

export const onAdsChoiceChanged = (handler: (record: AdsChoiceRecord) => void) =>
  listen<AdsChoiceRecord>("ads-choice-changed", (event) => handler(event.payload));
