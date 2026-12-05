import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import type { FriendsFriendUser } from "../../../../store/friends-store";
import { BackButton } from "../BackButton";
import { PlayerAvatar } from "../PlayerAvatar";
import { isOnlineState, statusMeta } from "../status";
import { useFriendActions } from "../useFriendActions";
import { POPOUT_CHAT_UUID } from "../popout";
import { isMobile } from "../../../../lib/platform";
import { cn } from "../../../../lib/utils";
import { CallButton } from "../../../voice/CallButton";
import { useCallTimer, useChatCallState } from "../../../voice/hooks";
import "../../../voice/voice-call.css";

export function ChatHeader({ friend, onOpenProfile }: { friend: FriendsFriendUser; onOpenProfile: () => void }) {
  const { t } = useTranslation();
  const { busy, togglePing, remove, popOut, confirmDialog } = useFriendActions();
  const online = isOnlineState(friend.state);
  const status = statusMeta(friend.state);
  const { call, shown, ringing } = useChatCallState(friend.uuid);
  const inCall = !isMobile && shown;
  const timer = useCallTimer(inCall && call && !ringing ? call.startedAt : null);

  return (
    <header
      className={cn("vc-header fw-line-b relative z-10 flex h-14 shrink-0 items-center gap-3 px-5", inCall && "vc-surface")}
      data-call={inCall}
      style={inCall ? undefined : { backgroundColor: "var(--fw-bg)" }}
    >
      <BackButton />
      <button
        type="button"
        className="flex min-w-0 flex-1 items-center gap-3 bg-transparent text-left"
        onClick={onOpenProfile}
        aria-label={t("friends.profile_open", { name: friend.username })}
      >
        <PlayerAvatar
          uuid={friend.uuid}
          name={friend.username}
          size={32}
          status={friend.state}
          ringColor="var(--fw-bg)"
        />
        <div className="min-w-0 flex-1">
          <h2 className="fw-name-lg fw-ink truncate">{friend.username}</h2>
          {inCall ? (
            <p className="fw-meta flex items-center gap-1.5 truncate text-[var(--fw-success)]">
              <Icon icon="solar:phone-calling-bold" className="h-3.5 w-3.5 shrink-0" />
              <span>{ringing ? t("voice.calling") : t("voice.in_call")}</span>
              {timer && <span className="fw-num">· {timer}</span>}
            </p>
          ) : (
            <p className="fw-meta fw-faint flex items-center gap-1.5 truncate">
              <span>{t(status.labelKey)}</span>
              {online && friend.server && (
                <>
                  <span aria-hidden>·</span>
                  <span className="fw-muted truncate">{t("friends.playing_on", { server: friend.server })}</span>
                </>
              )}
            </p>
          )}
        </div>
      </button>
      <div className="flex items-center gap-0.5">
        <CallButton friendUuid={friend.uuid} name={friend.username} />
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
          type="button"
          className="fw-icon-btn"
          onClick={() => remove(friend)}
          disabled={busy}
          title={t("friends.remove_friend")}
          aria-label={t("friends.remove_friend")}
        >
          <Icon icon="solar:user-minus-bold" className="h-4 w-4" />
        </button>
        {!POPOUT_CHAT_UUID && !isMobile && (
          <>
            <span className="mx-1.5 h-4 w-px" style={{ backgroundColor: "var(--fw-line-strong)" }} />
            <button
              type="button"
              className="fw-icon-btn"
              onClick={() => popOut(friend)}
              title={t("friends.menu.pop_out")}
              aria-label={t("friends.menu.pop_out")}
            >
              <Icon icon="solar:square-arrow-right-up-bold" className="h-4 w-4" />
            </button>
          </>
        )}
      </div>

      {confirmDialog}
    </header>
  );
}
