import { useCallback } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "../ui/GlobalToaster";
import type { useConfirmDialog } from "../../hooks/useConfirmDialog";

type Confirm = ReturnType<typeof useConfirmDialog>["confirm"];

export function useMcRealFeedback(confirm: Confirm) {
  const { t } = useTranslation();

  const failed = useCallback(() => toast.error(t("mcreal.action_failed")), [t]);

  const confirmDelete = useCallback(
    async (what: "post" | "comments") =>
      !!(await confirm({
        title: t(`mcreal.${what}.delete_title`),
        message: t(`mcreal.${what}.delete_body`),
        confirmText: t(`mcreal.${what}.delete`),
        cancelText: t("common.cancel"),
        type: "danger",
        icon: "solar:trash-bin-trash-bold",
      })),
    [confirm, t],
  );

  return { failed, confirmDelete };
}
