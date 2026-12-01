import { useEffect } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import type { FriendsFriendUser } from "../../../../store/friends-store";
import { FriendProfile } from "./FriendProfile";

interface FriendProfileOverlayProps {
  friend: FriendsFriendUser;
  onClose: () => void;
}

export function FriendProfileOverlay({ friend, onClose }: FriendProfileOverlayProps) {
  const { t } = useTranslation();

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => event.key === "Escape" && onClose();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  return (
    <div className="absolute inset-0 z-40 flex items-center justify-center bg-black/55 p-6" onClick={onClose}>
      <div
        role="dialog"
        aria-label={friend.username}
        className="fw-pane themed-radius relative max-h-full w-full max-w-[380px] overflow-y-auto shadow-2xl"
        onClick={(event) => event.stopPropagation()}
      >
        <button
          type="button"
          className="absolute right-2 top-2 z-10 flex h-8 w-8 items-center justify-center rounded-full bg-black/40 text-white"
          onClick={onClose}
          aria-label={t("common.close")}
        >
          <Icon icon="solar:close-circle-linear" className="h-5 w-5" />
        </button>
        <FriendProfile friend={friend} onMessage={onClose} />
      </div>
    </div>
  );
}
