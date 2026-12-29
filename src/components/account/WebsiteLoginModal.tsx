import { invoke } from "@tauri-apps/api/core";
import { Icon } from "@iconify/react";
import { toast } from "react-hot-toast";
import { useTranslation } from "react-i18next";
import { useAddMinecraftAccount } from "../../hooks/useAddMinecraftAccount";
import { useMinecraftAuthStore } from "../../store/minecraft-auth-store";
import { Modal } from "../ui/Modal";
import { Button } from "../ui/buttons/Button";
import { GuardedButton } from "../ui/buttons/GuardedButton";

interface WebsiteLoginModalProps {
  sessionId: string;
  onClose: () => void;
}

export function WebsiteLoginModal({ sessionId, onClose }: WebsiteLoginModalProps) {
  const { t } = useTranslation();
  const activeAccount = useMinecraftAuthStore((s) => s.activeAccount);

  const confirm = async () => {
    onClose();
    try {
      await invoke("confirm_auth_bridge", { sessionId });
      toast.success(t("deep_link.auth.success"));
    } catch (e) {
      console.error("[WebsiteLoginModal] Auth bridge confirm failed:", e);
      toast.error(t("deep_link.auth.error"));
    }
  };

  return (
    <Modal
      title={t("deep_link.auth.title")}
      onClose={onClose}
      width="sm"
      footer={
        <div className="flex justify-end gap-3">
          <Button variant="ghost" onClick={onClose}>
            {t("common.cancel")}
          </Button>
          {activeAccount ? (
            <GuardedButton variant="default" onClick={confirm}>
              {t("deep_link.auth.confirm")}
            </GuardedButton>
          ) : (
            <SignInButton />
          )}
        </div>
      }
    >
      <div className="p-6 text-white/80 font-minecraft">
        <p>
          {activeAccount
            ? t("deep_link.auth.description", { username: activeAccount.username })
            : t("deep_link.auth.not_logged_in")}
        </p>
      </div>
    </Modal>
  );
}

function SignInButton() {
  const { t } = useTranslation();
  const isLoading = useMinecraftAuthStore((s) => s.isLoading);
  const { startLogin } = useAddMinecraftAccount();
  return (
    <Button
      variant="default"
      onClick={startLogin}
      disabled={isLoading}
      icon={<Icon icon={isLoading ? "svg-spinners:ring-resize" : "simple-icons:microsoft"} className="w-5 h-5" />}
    >
      {isLoading ? t("auth.login_required.cta_loading") : t("auth.login_required.cta")}
    </Button>
  );
}
