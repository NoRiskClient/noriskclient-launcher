import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { useOutboxStore } from "../../../../store/outbox-store";

export function DeliveryNote({ id, reason }: { id: string; reason: string }) {
  const { t } = useTranslation();
  const retry = useOutboxStore((s) => s.retry);
  const discard = useOutboxStore((s) => s.discard);
  return (
    <div className="fw-undelivered fw-meta" role="alert">
      <Icon icon="solar:danger-circle-bold" className="h-3.5 w-3.5 shrink-0" />
      <span>{reason || t("chat.not_sent")}</span>
      <button type="button" onClick={() => void retry(id)}>
        {t("common.try_again")}
      </button>
      <button type="button" onClick={() => discard(id)}>
        {t("common.delete")}
      </button>
    </div>
  );
}
