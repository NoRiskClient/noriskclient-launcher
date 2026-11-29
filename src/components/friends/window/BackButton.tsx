import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { useFriendsStore } from "../../../store/friends-store";
import { POPOUT_CHAT_UUID } from "./popout";

export function BackButton() {
  const { t } = useTranslation();
  const openView = useFriendsStore((s) => s.openView);
  if (POPOUT_CHAT_UUID) return null;
  return (
    <button
      type="button"
      className="fw-icon-btn -ml-2 md:hidden"
      onClick={() => openView(null)}
      title={t("common.back")}
      aria-label={t("common.back")}
    >
      <Icon icon="solar:alt-arrow-left-linear" className="h-5 w-5" />
    </button>
  );
}
