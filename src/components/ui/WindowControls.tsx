import { Icon } from "@iconify/react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useTranslation } from "react-i18next";
import { cn } from "../../lib/utils";
import { isMobile } from "../../lib/platform";

const BUTTON = "titlebar-button-borderless w-5 h-5 flex items-center justify-center text-white/60 transition-colors";

export function WindowControls({ className }: { className?: string }) {
  if (isMobile) return null;
  return <DesktopWindowControls className={className} />;
}

function DesktopWindowControls({ className }: { className?: string }) {
  const { t } = useTranslation();
  const appWindow = getCurrentWindow();
  return (
    <div className={cn("flex items-center gap-3", className)}>
      <button
        type="button"
        className={cn(BUTTON, "hover:text-white")}
        onClick={() => appWindow.minimize()}
        title={t("window.minimize")}
        aria-label={t("window.minimize")}
      >
        <Icon icon="pixel:minus-solid" className="w-4 h-4" />
      </button>
      <button
        type="button"
        className={cn(BUTTON, "hover:text-white")}
        onClick={() => appWindow.toggleMaximize()}
        title={t("window.maximize")}
        aria-label={t("window.maximize")}
      >
        <Icon icon="pixel:expand-solid" className="w-4 h-4" />
      </button>
      <button
        type="button"
        className={cn(BUTTON, "hover:text-red-500")}
        onClick={() => appWindow.close()}
        title={t("window.close")}
        aria-label={t("window.close")}
      >
        <Icon icon="pixel:window-close-solid" className="w-4 h-4" />
      </button>
    </div>
  );
}
