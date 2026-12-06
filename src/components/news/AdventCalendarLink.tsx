import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Icon } from "@iconify/react";
import { adventCalendarUrl } from "../../lib/advent-calendar";
import {
  adventCalendarEnabled,
  getFeatureFlags,
  onFeatureFlagsUpdated,
} from "../../services/feature-flags-service";
import { openExternalUrl } from "../../services/tauri-service";
import { trackEvent } from "../../services/analytics-service";
import { useThemeStore } from "../../store/useThemeStore";

function useAdventCalendarFlag(): boolean {
  const [enabled, setEnabled] = useState(false);
  useEffect(() => {
    let active = true;
    getFeatureFlags()
      .then((flags) => active && setEnabled(adventCalendarEnabled(flags)))
      .catch(() => undefined);
    const unlisten = onFeatureFlagsUpdated((flags) => setEnabled(adventCalendarEnabled(flags)));
    return () => {
      active = false;
      void unlisten.then((stop) => stop());
    };
  }, []);
  return enabled;
}

function useAdventCalendarOpener(): (() => void) | null {
  const language = useThemeStore((state) => state.language);
  const enabled = useAdventCalendarFlag();
  if (!enabled) return null;
  return () => {
    void trackEvent("advent_calendar_opened");
    openExternalUrl(adventCalendarUrl(language)).catch((err) =>
      console.error("Failed to open the advent calendar:", err),
    );
  };
}

const FAIRY_LIGHTS = ["#e23b4e", "#ffd84d", "#4fd18b", "#6bb8ff", "#e23b4e", "#ffd84d", "#4fd18b", "#6bb8ff", "#e23b4e"];

export function AdventCalendarLink() {
  const { t } = useTranslation();
  const open = useAdventCalendarOpener();
  if (!open) return null;
  return (
    <button
      type="button"
      onClick={open}
      className="group relative mb-3 flex w-full items-center gap-2.5 rounded-md border border-[#e9c46a]/60 bg-[#0e2a1d]/85 px-3 pb-3 pt-3 text-left shadow-[0_6px_20px_-8px_rgba(0,0,0,0.7)] outline-none backdrop-blur-sm transition-[border-color,box-shadow,transform] duration-300 ease-out hover:border-[#e9c46a] hover:shadow-[0_0_18px_-4px_rgba(233,196,106,0.55)] motion-safe:hover:-translate-y-px"
    >
      <img src="/winter-cabin/snow-cap.png" alt="" draggable={false} className="pointer-events-none absolute inset-x-0 -top-px h-2 w-full [image-rendering:pixelated]" />
      <img src="/winter-cabin/pine-tree.png" alt="" draggable={false} className={`[image-rendering:pixelated] h-9 w-auto shrink-0 origin-bottom drop-shadow-[0_0_6px_rgba(255,216,77,0.35)] transition-[transform,filter] duration-500 ease-[cubic-bezier(0.34,1.56,0.64,1)] group-hover:drop-shadow-[0_0_10px_rgba(255,216,77,0.7)] motion-safe:group-hover:-rotate-6 motion-safe:group-hover:scale-110`} />
      <span className="flex flex-col gap-1">
        <span className="font-smallcaps text-base leading-none text-[#ffe9b8] [text-shadow:0_2px_0_#a3223a]">
          {t("advent_calendar.title")}
        </span>
        <span className="flex items-center gap-1.5 font-minecraft text-xs leading-none text-white/75 transition-colors duration-150 group-hover:text-white">
          <img src="/winter-cabin/gift.png" alt="" draggable={false} className={`[image-rendering:pixelated] h-2.5 w-2.5 transition-transform duration-300 ease-[cubic-bezier(0.34,1.56,0.64,1)] motion-safe:group-hover:-translate-y-0.5 motion-safe:group-hover:rotate-12`} />
          {t("advent_calendar.subtitle")}
          <Icon icon="solar:arrow-right-up-linear" className="h-3 w-3 transition-transform duration-300 ease-out motion-safe:group-hover:-translate-y-px motion-safe:group-hover:translate-x-px" />
        </span>
      </span>
      <span aria-hidden className="absolute inset-x-3 bottom-1 flex justify-between">
        {FAIRY_LIGHTS.map((color, i) => (
          <span
            key={i}
            className="h-1 w-1 opacity-70 transition-opacity duration-300 group-hover:opacity-100 motion-safe:animate-pulse"
            style={{ backgroundColor: color, boxShadow: `0 0 4px ${color}`, animationDelay: `${(i % 3) * 400}ms` }}
          />
        ))}
      </span>
    </button>
  );
}
