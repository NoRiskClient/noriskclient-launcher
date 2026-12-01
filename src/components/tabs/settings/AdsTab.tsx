import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { AccentButton } from "../../ui/AccentButton";
import { ToggleSwitch } from "../../ui/ToggleSwitch";
import { SettingsSection } from "../../ui/settings/SettingsSection";
import { SettingRow } from "../../ui/settings/SettingRow";
import { getAdStatus, onAdConsentMode, onAdStatusChanged } from "../../../services/ads-service";
import { useLauncherAdsStore } from "../../../store/launcher-ads-store";
import { useSettingsKeywords } from "./settings-context";
import { useOpenAdPause } from "../../ads/AdPauseDialog";
import { trackEvent } from "../../../services/analytics-service";

export function useAdSettings() {
  return useLauncherAdsStore((state) => state.active);
}

function usePersonalizedAds(enabled: boolean) {
  const [personalized, setPersonalized] = useState<boolean | null>(null);

  useEffect(() => {
    if (!enabled) {
      setPersonalized(null);
      return;
    }
    const load = () => {
      getAdStatus()
        .then((status) => setPersonalized(status.personalized))
        .catch(() => setPersonalized(null));
    };
    load();
    const unlisten = [onAdStatusChanged(load), onAdConsentMode(load)];
    return () => unlisten.forEach((stop) => stop.then((off) => off()).catch(() => {}));
  }, [enabled]);

  return personalized;
}

export function AdsTab() {
  const { t } = useTranslation();
  const kw = useSettingsKeywords();
  const available = useAdSettings();
  const openConsent = useLauncherAdsStore((state) => state.openConsent);
  const pausedUntil = useLauncherAdsStore((state) => state.pausedUntil);
  const resumeAds = useLauncherAdsStore((state) => state.resume);
  const resume = () => {
    resumeAds();
    void trackEvent("ads_pause_resumed");
  };
  const openPause = useOpenAdPause("settings");
  const enabled = useLauncherAdsStore((state) => state.record?.choice === "on");
  const choose = useLauncherAdsStore((state) => state.choose);
  const resetChoice = useLauncherAdsStore((state) => state.resetChoice);
  const personalized = usePersonalizedAds(available && enabled);
  const personalizedLabel =
    personalized === null
      ? t("settings.ads.personalized.unknown")
      : personalized
        ? t("settings.ads.personalized.on")
        : t("settings.ads.personalized.off");

  if (!available) return null;

  return (
    <div className="space-y-6">
      <SettingsSection
        id="settings-section-ads"
        title={t("settings.sections.ads")}
        icon="solar:play-circle-bold"
        keywords={kw("settings.sections.ads", "ads", "werbung", "consent", "privacy", "gdpr", "dsgvo")}
      >
        <SettingRow
          label={t("settings.ads.enabled")}
          description={t("settings.ads.enabled.tooltip")}
          searchKeywords={kw("settings.ads.enabled", "ads", "werbung", "an", "aus", "support", "unterstützen")}
        >
          <ToggleSwitch
            checked={enabled}
            onChange={(checked) => {
              choose(checked ? "on" : "off");
              void trackEvent(checked ? "ads_optin_accepted" : "ads_optin_declined", { source: "settings" });
            }}
            size="md"
          />
        </SettingRow>
        {enabled && (
          <SettingRow
            label={t("settings.ads.pause")}
            description={
              pausedUntil
                ? t("settings.ads.pause.until", { date: new Date(pausedUntil).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" }) })
                : t("settings.ads.pause.off")
            }
            searchKeywords={kw("settings.ads.pause", "pause", "pausieren", "werbung", "ads", "timer")}
          >
            <AccentButton className="w-auto" onClick={pausedUntil ? resume : openPause}>
              {pausedUntil ? t("settings.ads.pause.resume") : t("settings.ads.pause.button")}
            </AccentButton>
          </SettingRow>
        )}
        {enabled && (
          <>
            <SettingRow
              label={t("settings.ads.privacy")}
              description={t("settings.ads.privacy.tooltip")}
              searchKeywords={kw("settings.ads.privacy", "consent", "werbung", "privacy", "datenschutz")}
            >
              <AccentButton className="w-auto" onClick={openConsent}>
                {t("settings.ads.privacy.button")}
              </AccentButton>
            </SettingRow>
            <SettingRow
              label={t("settings.ads.personalized")}
              description={t("settings.ads.personalized.tooltip")}
              searchKeywords={kw("settings.ads.personalized", "personalized", "personalisiert", "tracking", "consent")}
            >
              <span className="font-minecraft text-sm text-white/70">{personalizedLabel}</span>
            </SettingRow>
          </>
        )}
        {import.meta.env.DEV && (
          <SettingRow label="Debug: Werbe-Entscheidung zurücksetzen" description="Löscht die Entscheidung in app.db und die Pause. Der Dialog kommt danach erneut.">
            <AccentButton className="w-auto" onClick={() => void resetChoice()}>
              Reset
            </AccentButton>
          </SettingRow>
        )}
      </SettingsSection>
    </div>
  );
}
