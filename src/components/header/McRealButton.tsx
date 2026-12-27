import { useEffect } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { useAccountScope } from "../../hooks/useAccountScope";
import { useMcRealOverlayStore } from "../../store/mcreal-overlay-store";
import { useMcRealStore } from "../../store/mcreal-store";
import { useMinecraftAuthStore } from "../../store/minecraft-auth-store";

export function McRealButton() {
  const { t } = useTranslation();
  const show = useMcRealOverlayStore((state) => state.show);
  const streakDays = useMcRealStore((state) => state.me?.streakDays ?? 0);
  const loadMe = useMcRealStore((state) => state.loadMe);
  const accountId = useMinecraftAuthStore((state) => state.activeAccount?.id);
  const scope = useAccountScope();

  useEffect(() => {
    if (accountId) void loadMe();
  }, [accountId, loadMe, scope]);

  return (
    <button
      onClick={show}
      className="relative p-2 text-white/70 hover:text-white transition-colors cursor-pointer"
      aria-label={t("nav.mcreal")}
    >
      <Icon icon="solar:camera-bold" className="w-5 h-5" />
      {streakDays > 0 && (
        <span className="absolute -top-1 -right-1 bg-amber-500 text-black text-[10px] font-minecraft min-w-[16px] h-[16px] flex items-center justify-center gap-px px-1 pointer-events-none leading-none">
          <Icon icon="solar:fire-bold" className="w-2.5 h-2.5" />
          {streakDays}
        </span>
      )}
    </button>
  );
}
