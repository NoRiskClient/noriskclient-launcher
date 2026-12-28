import { type FormEvent, useEffect, useState } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { Modal } from "../ui/Modal";
import { SearchStyleInput } from "../ui/Input";
import { Button } from "../ui/buttons/Button";
import { useDebounce } from "../../hooks/useDebounce";
import {
  MinecraftAuthService,
  type UsernameAvailability,
} from "../../services/minecraft-auth-service";
import { useMinecraftAuthStore } from "../../store/minecraft-auth-store";

const VALID_USERNAME = /^[a-zA-Z0-9_]{3,16}$/;
const CHECK_DELAY_MS = 800;

type UsernameStatus = UsernameAvailability | "RULES" | "CHECKING" | "CHECK_FAILED";

const STATUS_STYLE: Record<UsernameStatus, { icon: string; className: string }> = {
  RULES: { icon: "solar:info-circle-bold", className: "text-white/50" },
  CHECKING: { icon: "svg-spinners:ring-resize", className: "text-white/50" },
  AVAILABLE: { icon: "solar:check-circle-bold", className: "text-emerald-400" },
  DUPLICATE: { icon: "solar:close-circle-bold", className: "text-red-400" },
  NOT_ALLOWED: { icon: "solar:close-circle-bold", className: "text-red-400" },
  CHECK_FAILED: { icon: "solar:danger-triangle-bold", className: "text-red-400" },
};

function useUsernameStatus(username: string): UsernameStatus {
  const settled = useDebounce(username, CHECK_DELAY_MS);
  const [checked, setChecked] = useState<{ username: string; status: UsernameStatus }>();

  useEffect(() => {
    if (!VALID_USERNAME.test(settled)) return;
    let cancelled = false;
    MinecraftAuthService.checkUsername(settled)
      .catch((): UsernameStatus => "CHECK_FAILED")
      .then((status) => {
        if (!cancelled) setChecked({ username: settled, status });
      });
    return () => {
      cancelled = true;
    };
  }, [settled]);

  if (!VALID_USERNAME.test(username)) return "RULES";
  return checked?.username === username ? checked.status : "CHECKING";
}

export function UsernameSetupModal() {
  const { t } = useTranslation();
  const chooseUsername = useMinecraftAuthStore((s) => s.chooseUsername);
  const cancelUsernameSetup = useMinecraftAuthStore((s) => s.cancelUsernameSetup);
  const [username, setUsername] = useState("");
  const [saving, setSaving] = useState(false);
  const [failed, setFailed] = useState(false);
  const status = useUsernameStatus(username);
  const { icon, className } = STATUS_STYLE[failed ? "CHECK_FAILED" : status];
  const canSubmit = status === "AVAILABLE" && !saving;

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (!canSubmit) return;
    setSaving(true);
    setFailed(false);
    try {
      await chooseUsername(username);
    } catch (err) {
      console.error("Failed to set the Minecraft username:", err);
      setFailed(true);
      setSaving(false);
    }
  };

  return (
    <Modal
      title={t("auth.username.title")}
      titleIcon={<Icon icon="solar:user-id-bold" className="w-5 h-5" />}
      onClose={cancelUsernameSetup}
      closeOnClickOutside={false}
      hideCloseButton={saving}
      width="sm"
    >
      <form onSubmit={submit} className="p-6 space-y-4">
        <p className="text-sm font-minecraft text-white/70 leading-relaxed">
          {t("auth.username.description")}
        </p>
        <div className="space-y-2">
          <SearchStyleInput
            value={username}
            onChange={(event) => {
              setUsername(event.target.value);
              setFailed(false);
            }}
            placeholder={t("auth.username.placeholder")}
            icon="solar:user-bold"
            maxLength={16}
            disabled={saving}
            autoCapitalize="off"
            autoCorrect="off"
            autoFocus
          />
          <p className={`flex items-center gap-2 text-xs font-minecraft ${className}`}>
            <Icon icon={icon} className="w-4 h-4 flex-shrink-0" />
            {t(failed ? "auth.username.failed" : `auth.username.status.${status}`)}
          </p>
        </div>
        <div className="flex justify-end gap-3">
          <Button type="button" variant="ghost" size="md" onClick={cancelUsernameSetup} disabled={saving}>
            {t("common.cancel")}
          </Button>
          <Button type="submit" size="md" disabled={!canSubmit}>
            {t(saving ? "auth.processing" : "auth.username.submit")}
          </Button>
        </div>
      </form>
    </Modal>
  );
}
