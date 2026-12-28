import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { useFriendsStore } from "../../../store/friends-store";

export function ConnectionLine() {
  const { t } = useTranslation();
  const offline = useFriendsStore((s) => s.offline);
  return (
    <div className="fw-connection" data-shown={offline} role="status">
      {offline && (
        <p className="fw-meta">
          <Icon icon="svg-spinners:ring-resize" className="h-3 w-3 shrink-0" />
          {t("friends.reconnecting")}
        </p>
      )}
    </div>
  );
}
