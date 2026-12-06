import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { withAlpha } from "../lib/color";
import { useThemeStore } from "../store/useThemeStore";
import { tapHaptic } from "../lib/haptics";
import { cn } from "../lib/utils";
import { glassSurface } from "./glass";

export type MobileTab = "home" | "mcreal" | "friends" | "me";

export const MOBILE_TAB_BAR_SPACE = "calc(env(safe-area-inset-bottom) + 88px)";

const TABS: { id: MobileTab; icon: string; activeIcon: string; labelKey: string }[] = [
  { id: "home", icon: "solar:home-2-linear", activeIcon: "solar:home-2-bold", labelKey: "mobile.tabs.home" },
  { id: "mcreal", icon: "solar:camera-linear", activeIcon: "solar:camera-bold", labelKey: "mobile.tabs.mcreal" },
  { id: "friends", icon: "solar:users-group-rounded-linear", activeIcon: "solar:users-group-rounded-bold", labelKey: "mobile.tabs.friends" },
  { id: "me", icon: "solar:user-circle-linear", activeIcon: "solar:user-circle-bold", labelKey: "mobile.tabs.me" },
];

interface MobileTabBarProps {
  active: MobileTab;
  onSelect: (tab: MobileTab) => void;
  badges?: Partial<Record<MobileTab, number>>;
  pushedAway?: boolean;
}

export function MobileTabBar({ active, onSelect, badges = {}, pushedAway = false }: MobileTabBarProps) {
  const { t } = useTranslation();
  const accent = useThemeStore((s) => s.accentColor.value);

  const select = (tab: MobileTab) => {
    if (tab !== active) tapHaptic();
    onSelect(tab);
  };

  return (
    <nav
      className="pointer-events-none absolute inset-x-0 bottom-0 z-30 flex justify-center px-6"
      style={{
        paddingBottom: "calc(env(safe-area-inset-bottom) + 6px)",
        transform: pushedAway ? "translate3d(-28%, 0, 0)" : "none",
        opacity: pushedAway ? 0 : 1,
        visibility: pushedAway ? "hidden" : "visible",
        transition: `transform 320ms cubic-bezier(0.2, 0.9, 0.3, 1), opacity 240ms ease, visibility 0s linear ${pushedAway ? "320ms" : "0s"}`,
      }}
    >
      <div
        className="themed-radius pointer-events-auto flex w-full max-w-xs items-center gap-1 p-1.5 backdrop-blur-2xl backdrop-saturate-150"
        style={{
          ...glassSurface(accent, "solid"),
          boxShadow: `0 12px 32px rgba(0, 0, 0, 0.45), inset 0 1px 0 rgba(255, 255, 255, 0.08), 0 0 24px ${withAlpha(accent, 0.15)}`,
        }}
      >
        {TABS.map((tab) => {
          const isActive = tab.id === active;
          const badge = badges[tab.id] ?? 0;
          return (
            <button
              key={tab.id}
              type="button"
              onClick={() => select(tab.id)}
              aria-current={isActive ? "page" : undefined}
              className={cn(
                "themed-radius relative flex flex-1 flex-col items-center gap-0.5 border-0 py-1.5 outline-none transition-colors duration-200",
                isActive ? "text-white" : "bg-transparent text-white/55",
              )}
              style={isActive ? { backgroundColor: withAlpha(accent, 0.3) } : undefined}
            >
              <span className="relative">
                <Icon icon={isActive ? tab.activeIcon : tab.icon} className="h-6 w-6" style={isActive ? { color: accent } : undefined} />
                {badge > 0 && (
                  <span className="themed-badge absolute -right-2.5 -top-1 min-w-[16px] bg-red-500 px-1 text-center font-minecraft text-[10px] leading-4 text-white">
                    {badge > 9 ? "9+" : badge}
                  </span>
                )}
              </span>
              <span className="font-smallcaps text-[11px] leading-none">{t(tab.labelKey)}</span>
            </button>
          );
        })}
      </div>
    </nav>
  );
}
