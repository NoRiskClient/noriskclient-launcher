import type { ReactNode } from "react";
import { createPortal } from "react-dom";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { useThemeStore } from "../store/useThemeStore";
import { glassSurface } from "./glass";

interface MobileSheetProps {
  title: string;
  onClose: () => void;
  children: ReactNode;
  tall?: boolean;
}

export function MobileSheet({ title, onClose, children, tall = false }: MobileSheetProps) {
  const { t } = useTranslation();
  const accent = useThemeStore((s) => s.accentColor.value);
  return createPortal(
    <div className="fixed inset-0 z-[950] flex flex-col justify-end bg-black/55 backdrop-blur-[2px]" onClick={onClose}>
      <div
        className="themed-radius-top flex max-h-[88%] flex-col px-5 pt-2 backdrop-blur-2xl"
        style={{
          ...glassSurface(accent, "solid"),
          borderBottom: "none",
          paddingBottom: "calc(env(safe-area-inset-bottom) + 16px)",
          ...(tall ? { height: "80%" } : {}),
        }}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="themed-radius mx-auto mb-3 h-1.5 w-10 bg-white/25" />
        <div className="mb-4 flex items-center justify-between">
          <h2 className="font-minecraft text-xl normal-case text-white">{title}</h2>
          <button type="button" className="text-white/60" onClick={onClose} aria-label={t("common.close")}>
            <Icon icon="solar:close-circle-bold" className="h-7 w-7" />
          </button>
        </div>
        <div className="min-h-0 flex-1">{children}</div>
      </div>
    </div>,
    document.body,
  );
}
