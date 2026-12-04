import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { AccentButton } from "../ui/AccentButton";
import { cn } from "../../lib/utils";
import { isPaused } from "../../lib/ads-pause";
import { AD_SLOTS, CHAT_AD_SLOT, FRIENDS_AD_SLOT, LOG_AD_SLOT, MAIN_AD_SLOT } from "../../services/ads-service";
import { useLauncherAdsStore } from "../../store/launcher-ads-store";
import { useThemeStore } from "../../store/useThemeStore";
import { trackEvent } from "../../services/analytics-service";

const PLACE_ICONS: Record<string, string> = {
  [MAIN_AD_SLOT]: "solar:home-2-bold",
  [FRIENDS_AD_SLOT]: "solar:users-group-rounded-bold",
  [LOG_AD_SLOT]: "solar:document-text-bold",
  [CHAT_AD_SLOT]: "solar:chat-round-dots-bold",
};

const formatPauseEnd = (until: number) =>
  new Date(until).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });

export function useAdPlaces() {
  const shownSlots = useLauncherAdsStore((state) => state.slots);
  const pauses = useLauncherAdsStore((state) => state.pauses);
  const now = Date.now();
  return AD_SLOTS.filter((slot) => shownSlots[slot]).map((slot) => ({
    slot,
    pausedUntil: isPaused(pauses, slot, now) ? pauses[slot] : null,
  }));
}

export function AdPlaces({ onPause }: { onPause: (slot: string) => void }) {
  const { t } = useTranslation();
  const accent = useThemeStore((state) => state.accentColor.value);
  const resumeSlot = useLauncherAdsStore((state) => state.resumeSlot);
  const places = useAdPlaces();

  return (
    <div className="grid grid-cols-2 gap-2">
      {places.map(({ slot, pausedUntil }) => (
        <div
          key={slot}
          className={cn(
            "flex items-center gap-3 rounded-md border p-3 transition-colors",
            pausedUntil ? "border-white/10 bg-black/20" : "bg-white/5",
          )}
          style={pausedUntil ? undefined : { borderColor: `${accent}66` }}
        >
          <div
            className="flex h-9 w-9 shrink-0 items-center justify-center rounded-md"
            style={{ backgroundColor: pausedUntil ? "rgba(255,255,255,0.06)" : `${accent}26` }}
          >
            <Icon
              icon={PLACE_ICONS[slot]}
              className="h-5 w-5"
              style={{ color: pausedUntil ? "rgba(255,255,255,0.4)" : accent }}
            />
          </div>
          <div className="min-w-0 flex-1 font-minecraft normal-case">
            <p className={cn("truncate text-base", pausedUntil ? "text-white/50" : "text-white")}>
              {t(`ads.pause.place.${slot}`)}
            </p>
            <p className="flex items-center gap-1.5 truncate text-xs text-white/45">
              {!pausedUntil && <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-emerald-400" />}
              {pausedUntil
                ? t("settings.ads.places.paused_until", { date: formatPauseEnd(pausedUntil) })
                : t("settings.ads.places.running")}
            </p>
          </div>
          <AccentButton
            className="w-36 shrink-0 justify-center"
            icon={pausedUntil ? "solar:play-bold" : "solar:pause-bold"}
            onClick={() => {
              if (!pausedUntil) {
                onPause(slot);
                return;
              }
              resumeSlot(slot);
              void trackEvent("ads_pause_resumed", { place: slot });
            }}
          >
            {pausedUntil ? t("settings.ads.places.resume") : t("settings.ads.pause.button")}
          </AccentButton>
        </div>
      ))}
    </div>
  );
}
