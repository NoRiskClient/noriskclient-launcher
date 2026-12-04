import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { useLauncherAdsStore } from "../../store/launcher-ads-store";
import type { AdSize } from "../../services/ads-service";
import { AdSlot } from "./AdSlot";
import { AdFallback } from "./AdFallback";
import { useOpenAdPause } from "./AdPauseDialog";
import { cn } from "../../lib/utils";
import { isPaused } from "../../lib/ads-pause";

export { MAIN_AD_SLOT, FRIENDS_AD_SLOT, LOG_AD_SLOT, CHAT_AD_SLOT } from "../../services/ads-service";
const FALLBACK_DELAY_MS = 5000;

export function useAdSize(slot: string): AdSize | null {
  const active = useLauncherAdsStore((state) => state.active);
  const size = useLauncherAdsStore((state) => state.slots[slot]);
  const paused = useLauncherAdsStore((state) => isPaused(state.pauses, slot, Date.now()));
  const optedIn = useLauncherAdsStore((state) => state.record?.choice === "on");
  return active && size && optedIn && !paused ? size : null;
}

export function AdCaption({ slot }: { slot: string }) {
  const { t } = useTranslation();
  const openPause = useOpenAdPause("rail");
  return (
    <div className="flex items-center justify-between gap-2 px-0.5 font-minecraft text-[10px] uppercase tracking-wider text-white/35">
      <span>{t("ads.label")}</span>
      <button
        type="button"
        onClick={() => openPause(slot)}
        className="truncate uppercase tracking-wider text-white/50 hover:text-white transition-colors"
      >
        {t("ads.disable")}
      </button>
    </div>
  );
}

export function AdFrame({ slot, size }: { slot: string; size: AdSize }) {
  const [adShown, setAdShown] = useState(false);
  const [fallbackVisible, setFallbackVisible] = useState(false);

  useEffect(() => {
    if (adShown) {
      setFallbackVisible(false);
      return;
    }
    const timer = window.setTimeout(() => setFallbackVisible(true), FALLBACK_DELAY_MS);
    return () => window.clearTimeout(timer);
  }, [adShown]);
  return (
    <div
      className="relative shrink-0 rounded-md overflow-hidden"
      style={{ width: size.width, height: size.height }}
    >
      {fallbackVisible && (
        <div className="absolute inset-0 animate-in fade-in duration-500">
          <AdFallback />
        </div>
      )}
      <AdSlot slot={slot} className="relative" onShownChange={setAdShown} />
    </div>
  );
}

export function AdPanel({ slot, className }: { slot: string; className?: string }) {
  const size = useAdSize(slot);
  if (!size) return null;
  return (
    <div className={cn("shrink-0 space-y-2", className)} style={{ width: size.width }}>
      <AdFrame slot={slot} size={size} />
      <AdCaption slot={slot} />
    </div>
  );
}
