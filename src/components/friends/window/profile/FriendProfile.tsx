import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import type { FriendsFriendUser } from "../../../../store/friends-store";
import { useFriendActions } from "../useFriendActions";
import { PlayerProfile } from "./PlayerProfile";

interface FriendProfileProps {
  friend: FriendsFriendUser;
  onMessage: () => void;
  onBack?: () => void;
  heroTop?: string;
  wide?: boolean;
}

export function FriendProfile({ friend, onMessage, onBack, heroTop, wide }: FriendProfileProps) {
  const { t } = useTranslation();
  const { busy, togglePing, remove, confirmDialog } = useFriendActions();
  return (
    <>
      <PlayerProfile
        player={friend}
        onBack={onBack}
        heroTop={heroTop}
        wide={wide}
        actions={
          <>
            <button
              type="button"
              className="fw-btn h-11 flex-1 justify-center !text-white"
              style={{ backgroundColor: "var(--fw-accent)", borderColor: "var(--fw-accent)" }}
              onClick={onMessage}
            >
              <Icon icon="solar:chat-round-dots-bold" className="h-5 w-5" />
              {t("friends.profile_message")}
            </button>
            <button
              type="button"
              className="fw-btn fw-btn-ghost h-11 w-11 !px-0"
              data-active={!!friend.pingEnabled}
              onClick={() => togglePing(friend)}
              disabled={busy}
              aria-label={friend.pingEnabled ? t("friends.ping_disable") : t("friends.ping_enable")}
              aria-pressed={!!friend.pingEnabled}
            >
              <Icon icon={friend.pingEnabled ? "solar:bell-bing-bold" : "solar:bell-linear"} className="h-5 w-5" />
            </button>
            <button
              type="button"
              className="fw-btn fw-btn-ghost h-11 w-11 !px-0"
              onClick={() => remove(friend)}
              disabled={busy}
              aria-label={t("friends.remove_friend")}
            >
              <Icon icon="solar:user-minus-bold" className="h-5 w-5" />
            </button>
          </>
        }
      />
      {confirmDialog}
    </>
  );
}
