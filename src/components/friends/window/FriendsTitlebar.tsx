import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { WindowControls } from "../../ui/WindowControls";

interface FriendsTitlebarProps {
  onRefresh: () => void;
  refreshing: boolean;
}

export function FriendsTitlebar({ onRefresh, refreshing }: FriendsTitlebarProps) {
  const { t } = useTranslation();

  return (
    <header className="fw-titlebar relative z-10 flex h-10 shrink-0 select-none items-center pl-3 pr-1" data-tauri-drag-region>
      <div className="pointer-events-none flex flex-1 items-center gap-2">
        <img src="/logo.png" alt="" className="h-4 w-4 object-contain" draggable={false} />
        <span className="fw-label fw-accent" style={{ fontSize: "var(--fw-text-sm)" }}>
          {t("friends.window_title")}
        </span>
      </div>

      <div className="flex items-center gap-0.5">
        <button
          type="button"
          className="fw-icon-btn"
          onClick={onRefresh}
          disabled={refreshing}
          title={t("common.refresh")}
          aria-label={t("common.refresh")}
        >
          <Icon icon="solar:refresh-bold" className={refreshing ? "h-3.5 w-3.5 animate-spin" : "h-3.5 w-3.5"} />
        </button>
        <span className="mx-2 h-4 w-px" style={{ backgroundColor: "var(--fw-line-strong)" }} />
        <WindowControls className="mr-2" />
      </div>
    </header>
  );
}
