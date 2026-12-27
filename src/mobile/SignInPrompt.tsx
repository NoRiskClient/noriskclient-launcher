import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { Button } from "../components/ui/buttons/Button";
import { useMinecraftAuthStore } from "../store/minecraft-auth-store";
import { MOBILE_TAB_BAR_SPACE } from "./MobileTabBar";
import "../components/friends/window/friends-window.css";

export function SignInPrompt() {
  const { t } = useTranslation();
  const addAccount = useMinecraftAuthStore((s) => s.addAccount);

  return (
    <div
      className="fw-root flex h-full flex-col items-center justify-center !border-0 !bg-transparent !bg-none px-8 text-center"
      style={{ paddingBottom: MOBILE_TAB_BAR_SPACE }}
    >
      <span className="fw-icon-tile mb-4">
        <Icon icon="solar:user-circle-bold" className="h-6 w-6" />
      </span>
      <p className="fw-name-lg fw-ink">{t("mobile.sign_in.title")}</p>
      <p className="fw-meta fw-faint mt-1.5">{t("mobile.sign_in.body")}</p>
      <div className="mt-5">
        <Button variant="flat" onClick={() => void addAccount()}>
          {t("mobile.sign_in.action")}
        </Button>
      </div>
    </div>
  );
}
