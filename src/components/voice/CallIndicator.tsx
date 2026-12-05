import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { isMobile } from "../../lib/platform";
import { useFriendCall } from "./hooks";

export function CallIndicator({ friendUuid }: { friendUuid: string }) {
  const { t } = useTranslation();
  const call = useFriendCall(friendUuid);
  if (isMobile || !call || call.members.length === 0) return null;
  return (
    <span className="vc-indicator" title={t("voice.ongoing")} aria-label={t("voice.ongoing")}>
      <Icon icon="solar:phone-calling-bold" className="h-3.5 w-3.5" />
    </span>
  );
}
