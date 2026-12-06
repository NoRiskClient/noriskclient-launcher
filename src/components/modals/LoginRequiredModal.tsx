import { useCallback, useEffect, useRef } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { Modal } from "../ui/Modal";
import { Button } from "../ui/buttons/Button";
import { useThemeStore } from "../../store/useThemeStore";
import { useMinecraftAuthStore } from "../../store/minecraft-auth-store";
import { useAddMinecraftAccount } from "../../hooks/useAddMinecraftAccount";

interface LoginRequiredModalProps {
  onClose: () => void;
  profileName?: string;
  onAuthenticated?: () => void;
}

export function LoginRequiredModal({
  onClose,
  profileName,
  onAuthenticated,
}: LoginRequiredModalProps) {
  const { t } = useTranslation();
  const accentColor = useThemeStore((s) => s.accentColor);
  const isLoading = useMinecraftAuthStore((s) => s.isLoading);
  const activeAccount = useMinecraftAuthStore((s) => s.activeAccount);
  const { startLogin } = useAddMinecraftAccount();

  const resumedRef = useRef(false);
  const signedInAtOpenRef = useRef(Boolean(activeAccount));

  const resumeLaunch = useCallback(() => {
    if (resumedRef.current) return;
    resumedRef.current = true;
    onClose();
    onAuthenticated?.();
  }, [onClose, onAuthenticated]);

  useEffect(() => {
    if (!signedInAtOpenRef.current && activeAccount) resumeLaunch();
  }, [activeAccount, resumeLaunch]);

  const signInAndResume = async () => {
    if (await startLogin()) resumeLaunch();
  };

  return (
    <Modal
      title={t("auth.login_required.headline")}
      titleIcon={<Icon icon="solar:login-3-bold" className="w-5 h-5" />}
      onClose={onClose}
      width="sm"
    >
      <div className="p-6 flex flex-col items-center text-center">
        {profileName && (
          <div className="flex items-center gap-2 mb-4">
            <Icon icon="solar:play-bold" className="w-3.5 h-3.5" style={{ color: accentColor.value }} />
            <span className="text-xs font-minecraft text-white/70 truncate max-w-[18rem]">
              {t("auth.login_required.for_profile", { profile: profileName })}
            </span>
          </div>
        )}

        <p className="text-sm font-minecraft text-white/70 leading-relaxed">
          {t("auth.login_required.description")}
        </p>

        <Button
          onClick={signInAndResume}
          disabled={isLoading}
          variant="default"
          size="md"
          widthClassName="w-full"
          className="mt-6"
          icon={
            <Icon
              icon={isLoading ? "svg-spinners:ring-resize" : "simple-icons:microsoft"}
              className="w-5 h-5"
            />
          }
        >
          {isLoading ? t("auth.login_required.cta_loading") : t("auth.login_required.cta")}
        </Button>

        <button
          onClick={onClose}
          className="mt-3 text-xs font-minecraft text-white/40 hover:text-white/75 transition-colors"
        >
          {t("auth.login_required.later")}
        </button>
      </div>
    </Modal>
  );
}
