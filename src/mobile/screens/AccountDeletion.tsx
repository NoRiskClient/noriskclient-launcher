import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "../../components/ui/GlobalToaster";
import { Button } from "../../components/ui/buttons/Button";
import { formatLegalDate } from "../../config/legal";
import { useConfirmDialog } from "../../hooks/useConfirmDialog";
import { accountDisplayName } from "../../lib/account";
import { cancelAccountDeletion, getAccountDeletion, requestAccountDeletion } from "../../services/account-deletion-service";
import { useMinecraftAuthStore } from "../../store/minecraft-auth-store";
import type { MinecraftAccount } from "../../types/minecraft";
import { translateApiError } from "../../utils/nrc-error-translations";

export function AccountDeletion({ account }: { account: MinecraftAccount }) {
  const { t, i18n } = useTranslation();
  const removeAccount = useMinecraftAuthStore((s) => s.removeAccount);
  const { confirm, confirmDialog } = useConfirmDialog();
  const [dueAt, setDueAt] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const name = accountDisplayName(account);

  useEffect(() => {
    let current = true;
    setDueAt(null);
    getAccountDeletion()
      .then((date) => current && setDueAt(date))
      .catch((error) => console.error("[AccountDeletion] Failed to load:", error));
    return () => {
      current = false;
    };
  }, [account.id]);

  const run = async (action: () => Promise<void>) => {
    setBusy(true);
    try {
      await action();
    } catch (error) {
      toast.error(translateApiError(error));
    } finally {
      setBusy(false);
    }
  };

  const requestDeletion = async () => {
    const confirmed = await confirm({
      title: t("account_deletion.title"),
      message: t("account_deletion.body"),
      inputLabel: t("account_deletion.type_name", { name }),
      requireTypedText: account.username,
      inputPlaceholder: account.username,
      confirmText: t("account_deletion.confirm"),
      cancelText: t("common.cancel"),
      type: "danger",
      icon: "solar:trash-bin-trash-bold",
    });
    if (!confirmed) return;
    await run(async () => {
      const date = await requestAccountDeletion();
      await removeAccount(account.id);
      if (date) toast.success(t("account_deletion.scheduled", { date: formatLegalDate(date, i18n.language) }));
    });
  };

  const keepAccount = () =>
    run(async () => {
      setDueAt(await cancelAccountDeletion());
      toast.success(t("account_deletion.cancelled"));
    });

  return (
    <>
      {dueAt ? (
        <div className="space-y-3 px-4 py-3.5 text-center">
          <p className="font-minecraft text-sm normal-case text-red-300">
            {t("account_deletion.pending", { name, date: formatLegalDate(dueAt, i18n.language) })}
          </p>
          <Button variant="flat" widthClassName="w-full" disabled={busy} onClick={() => void keepAccount()}>
            {t("account_deletion.keep")}
          </Button>
        </div>
      ) : (
        <button
          type="button"
          disabled={busy}
          className="w-full bg-transparent py-3.5 text-center font-minecraft text-lg normal-case text-red-400 active:bg-white/5"
          onClick={() => void requestDeletion()}
        >
          {t("account_deletion.action")}
        </button>
      )}
      {confirmDialog}
    </>
  );
}
