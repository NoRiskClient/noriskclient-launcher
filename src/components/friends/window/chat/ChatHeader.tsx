import { useRef, useState } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import type { FriendsFriendUser } from "../../../../store/friends-store";
import { BackButton } from "../BackButton";
import { PlayerAvatar } from "../PlayerAvatar";
import { RemoveFriendPopover } from "../RemoveFriendPopover";
import { isOnlineState, statusMeta } from "../status";
import { useFriendActions } from "../useFriendActions";

export function ChatHeader({ friend }: { friend: FriendsFriendUser }) {
  const { t } = useTranslation();
  const { busy, togglePing, remove } = useFriendActions();
  const [confirmOpen, setConfirmOpen] = useState(false);
  const removeRef = useRef<HTMLButtonElement>(null);
  const online = isOnlineState(friend.state);
  const status = statusMeta(friend.state);

  return (
    <header className="fw-line-b flex h-14 shrink-0 items-center gap-3 px-5">
      <BackButton />
      <PlayerAvatar
        uuid={friend.uuid}
        name={friend.username}
        size={32}
        status={friend.state}
        ringColor="var(--fw-bg)"
      />
      <div className="min-w-0 flex-1">
        <h2 className="fw-name-lg fw-ink truncate">{friend.username}</h2>
        <p className="fw-meta fw-faint flex items-center gap-1.5 truncate">
          <span>{t(status.labelKey)}</span>
          {online && friend.server && (
            <>
              <span aria-hidden>·</span>
              <span className="fw-muted truncate">{t("friends.playing_on", { server: friend.server })}</span>
            </>
          )}
        </p>
      </div>
      <div className="flex items-center gap-0.5">
        <button
          type="button"
          className="fw-icon-btn"
          data-active={!!friend.pingEnabled}
          onClick={() => togglePing(friend)}
          disabled={busy}
          title={friend.pingEnabled ? t("friends.ping_disable") : t("friends.ping_enable")}
          aria-label={friend.pingEnabled ? t("friends.ping_disable") : t("friends.ping_enable")}
          aria-pressed={!!friend.pingEnabled}
        >
          <Icon icon={friend.pingEnabled ? "solar:bell-bing-bold" : "solar:bell-linear"} className="h-4 w-4" />
        </button>
        <button
          ref={removeRef}
          type="button"
          className="fw-icon-btn"
          data-active={confirmOpen}
          onClick={() => setConfirmOpen((v) => !v)}
          title={t("friends.remove_friend")}
          aria-label={t("friends.remove_friend")}
        >
          <Icon icon="solar:user-minus-bold" className="h-4 w-4" />
        </button>
      </div>

      <RemoveFriendPopover
        friend={confirmOpen ? friend : null}
        anchorRef={removeRef}
        removing={busy}
        onConfirm={remove}
        onClose={() => setConfirmOpen(false)}
      />
    </header>
  );
}
