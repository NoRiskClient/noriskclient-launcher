import type { RefObject } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import type { FriendsFriendUser } from "../../../store/friends-store";
import { Popover } from "./Popover";

interface RemoveFriendPopoverProps {
  friend: FriendsFriendUser | null;
  anchorRef: RefObject<HTMLElement>;
  removing: boolean;
  onConfirm: (friend: FriendsFriendUser) => void;
  onClose: () => void;
}

export function RemoveFriendPopover({ friend, anchorRef, removing, onConfirm, onClose }: RemoveFriendPopoverProps) {
  const { t } = useTranslation();
  return (
    <Popover open={!!friend} onClose={onClose} anchorRef={anchorRef} width={260} align="end">
      {friend && (
        <div className="p-2.5">
          <p className="fw-name fw-ink">{t("friends.remove_title", { name: friend.username })}</p>
          <p className="fw-meta fw-faint mt-1">{t("friends.remove_body")}</p>
          <div className="mt-3 flex justify-end gap-1.5">
            <button type="button" className="fw-btn fw-btn-ghost" onClick={onClose}>
              {t("common.cancel")}
            </button>
            <button type="button" className="fw-btn fw-btn-danger" onClick={() => onConfirm(friend)} disabled={removing}>
              {removing ? <Icon icon="svg-spinners:ring-resize" className="h-4 w-4" /> : t("friends.remove_action")}
            </button>
          </div>
        </div>
      )}
    </Popover>
  );
}
