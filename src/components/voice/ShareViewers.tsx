import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { useFriendsStore } from "../../store/friends-store";
import { sameUuid } from "../../lib/uuid";

export function ShareViewers({ viewers }: { viewers: string[] }) {
  const { t } = useTranslation();
  const friends = useFriendsStore((s) => s.friends);
  const label = t("voice.share.viewers", { count: viewers.length });
  const names = viewers.flatMap((uuid) => friends.find((f) => sameUuid(f.uuid, uuid))?.username ?? []);
  return (
    <span className="fw-meta fw-num inline-flex shrink-0 items-center gap-1" title={names.join(", ") || label} aria-label={label} role="img">
      <Icon icon="solar:eye-bold" className="h-3.5 w-3.5" />
      {viewers.length}
    </span>
  );
}
