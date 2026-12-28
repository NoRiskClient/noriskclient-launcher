import React, { useState } from "react";
import { useTranslation } from "react-i18next";
import { Modal } from "../ui/Modal";
import { Button } from "../ui/buttons/Button";
import { Icon } from "@iconify/react";

interface ConfirmDeleteDialogProps {
  isOpen: boolean;
  itemName: string;
  onClose: () => void;
  onConfirm: () => void | Promise<unknown>;
  isDeleting?: boolean;
  title?: string;
  message?: React.ReactNode;
}

export function ConfirmDeleteDialog({
  isOpen,
  itemName,
  onClose,
  onConfirm,
  isDeleting = false,
  title,
  message,
}: ConfirmDeleteDialogProps) {
  const { t } = useTranslation();
  const [pending, setPending] = useState(false);
  const busy = isDeleting || pending;

  const confirm = async () => {
    if (busy) return;
    setPending(true);
    try {
      await onConfirm();
    } finally {
      setPending(false);
    }
  };

  if (!isOpen) {
    return null;
  }

  const dialogTitle = title || t('confirm_delete.title', { name: itemName });
  const dialogMessage = message || (
    <div className="flex items-center gap-5">
      <div className="flex h-14 w-14 flex-shrink-0 items-center justify-center rounded-lg border border-red-500/25 bg-red-500/10">
        <Icon icon="solar:trash-bin-trash-bold-duotone" className="h-8 w-8 text-red-400" />
      </div>
      <div className="flex min-w-0 flex-col gap-2">
        <p className="font-minecraft text-xl leading-snug text-white/90 break-words">
          {t('confirm_delete.message', { name: itemName })}
        </p>
        <p className="flex items-center gap-2 font-minecraft text-base text-red-300/85">
          <Icon icon="solar:danger-triangle-bold" className="h-4 w-4 flex-shrink-0" />
          {t('confirm_delete.cannot_undo')}
        </p>
      </div>
    </div>
  );

  const dialogFooter = (
    <div className="flex justify-end items-center gap-3">
      <Button variant="secondary" size="lg" onClick={onClose} disabled={busy}>
        {t('common.cancel')}
      </Button>
      <Button
        variant="destructive"
        size="lg"
        onClick={confirm}
        disabled={busy}
        icon={busy ? <Icon icon="svg-spinners:ring-resize" className="h-4 w-4" /> : null}
      >
        {busy ? t('confirm_delete.button.deleting') : t('confirm_delete.button.delete')}
      </Button>
    </div>
  );

  return (
    <Modal
      title={dialogTitle}
      onClose={onClose}
      width="md"
      footer={dialogFooter}
    >
      <div className="px-6 py-7">
        {dialogMessage}
      </div>
    </Modal>
  );
} 