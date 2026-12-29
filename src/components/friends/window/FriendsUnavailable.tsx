import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";

export function FriendsUnavailable({ message, onRetry }: { message: string | null; onRetry: () => void }) {
  const { t } = useTranslation();
  return (
    <div className="relative z-10 m-auto flex max-w-sm flex-col items-center px-6 text-center">
      <span className="fw-icon-tile mb-4">
        <Icon icon="solar:cloud-cross-bold" className="h-6 w-6" />
      </span>
      <p className="fw-name-lg fw-ink">{t("friends.unavailable_title")}</p>
      <p className="fw-meta fw-faint mt-1.5">{t("friends.unavailable_body")}</p>
      {message && <p className="fw-meta fw-faint mt-3 break-words opacity-70">{message}</p>}
      <button type="button" className="fw-btn fw-btn-ghost mt-5" onClick={onRetry}>
        {t("common.try_again")}
      </button>
    </div>
  );
}
