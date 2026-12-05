import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Icon } from "@iconify/react";
import { useThemeStore } from "../../store/useThemeStore";
import { useLauncherAdsStore } from "../../store/launcher-ads-store";
import { shouldRemindAboutAds, type AdsChoice } from "../../lib/ads-optin";
import { trackEvent } from "../../services/analytics-service";
import { Cta, Grid } from "./AdFallback";
import { MAIN_AD_SLOT } from "./AdCard";

export function useAskForAds() {
  return useLauncherAdsStore(
    (state) => state.active && !!state.slots[MAIN_AD_SLOT] && shouldRemindAboutAds(state.record, Date.now()),
  );
}

export function AdOptInWidget({ width, height }: { width: number; height: number }) {
  const { t } = useTranslation();
  const accent = useThemeStore((state) => state.accentColor.value);
  const choose = useLauncherAdsStore((state) => state.choose);
  const [more, setMore] = useState(false);

  const noteVisit = useLauncherAdsStore((state) => state.noteVisit);

  useEffect(() => {
    noteVisit();
    void trackEvent("ads_optin_shown", { source: "widget" });
  }, [noteVisit]);

  const answer = (choice: AdsChoice) => {
    choose(choice);
    void trackEvent(choice === "on" ? "ads_optin_accepted" : "ads_optin_declined", { source: "widget" });
  };

  return (
    <div
      className="relative isolate shrink-0 overflow-hidden rounded-md font-minecraft normal-case select-none animate-in fade-in duration-500"
      style={{ width, height }}
    >
      <div
        className="absolute inset-0"
        style={{
          background: `radial-gradient(circle at 85% 0%, ${accent}59, transparent 60%), linear-gradient(160deg, ${accent}26, ${accent}08), rgba(0, 0, 0, 0.55)`,
        }}
      />
      <Grid accent={accent} />
      <div className="relative flex h-full flex-col justify-between gap-2 p-4">
        <div className="flex min-h-0 flex-col gap-2">
          <div className="flex items-center gap-2 whitespace-nowrap text-xs text-white/50">
            <Icon icon="solar:heart-bold" className="h-4 w-4 shrink-0 text-rose-300" />
            {t("ads.optin.tag")}
          </div>
          {more ? (
            <p className="custom-scrollbar min-h-0 overflow-y-auto pr-1 text-xs leading-snug text-white/70 animate-in fade-in duration-300">
              {t("ads.optin.details")}
            </p>
          ) : (
            <>
              <p className="text-lg leading-tight text-white">{t("ads.optin.title")}</p>
              <p className="text-xs leading-snug text-white/60">{t("ads.optin.text")}</p>
            </>
          )}
        </div>
        <div className="flex flex-col gap-2">
          <button type="button" className="w-full" onClick={() => answer("on")}>
            <Cta className="w-full">{t("ads.optin.accept")}</Cta>
          </button>
          <div className="flex items-center justify-between whitespace-nowrap text-xs">
            <button
              type="button"
              onClick={() => {
                if (!more) void trackEvent("ads_optin_more");
                setMore(!more);
              }}
              className="text-white/45 underline-offset-2 transition-colors hover:text-white hover:underline"
            >
              {more ? t("ads.optin.less") : t("ads.optin.more")}
            </button>
            <button type="button" onClick={() => answer("off")} className="text-white/45 transition-colors hover:text-white">
              {t("ads.optin.decline")}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
