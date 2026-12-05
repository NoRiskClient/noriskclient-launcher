import { memo, type MouseEvent } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import type { FriendsFriendUser } from "../../../../store/friends-store";
import type { ChatMessage } from "../../../../store/chat-store";
import { PlayerAvatar } from "../PlayerAvatar";
import { formatClock, formatDayLabel } from "../time";
import { isMobile } from "../../../../lib/platform";
import { useLongPress } from "../../../../hooks/useLongPress";
import { isCallCard } from "../../../../lib/voice-call";
import { CallCardLine } from "../../../voice/CallCardLine";

export function ConversationStart({ friend }: { friend: FriendsFriendUser }) {
  const { t } = useTranslation();
  return (
    <p className="fw-meta fw-faint px-5 pb-1 pt-6 text-center">
      {t("chat.conversation_start", { name: friend.username })}
    </p>
  );
}

interface MessageRowProps {
  message: ChatMessage;
  ts: number;
  newDay: boolean;
  first: boolean;
  last: boolean;
  own: boolean;
  friendUuid: string;
  friendName: string;
  onOpenProfile: () => void;
  onMenu?: (message: ChatMessage, event?: MouseEvent) => void;
}

export const MessageRow = memo(function MessageRow({
  message,
  ts,
  newDay,
  first,
  last,
  own,
  friendUuid,
  friendName,
  onOpenProfile,
  onMenu,
}: MessageRowProps) {
  const { t } = useTranslation();
  const clock = formatClock(ts);
  const deleted = !!message.deletedAt;
  const menu = !deleted && onMenu ? (event?: MouseEvent) => onMenu(message, event) : undefined;
  const longPress = useLongPress(isMobile && menu ? () => menu() : undefined);

  const dayDivider = newDay && ts > 0 && (
    <div className="fw-divider" role="separator">
      <span className="fw-label">{formatDayLabel(ts, t)}</span>
    </div>
  );

  if (isCallCard(message.card)) {
    return (
      <>
        {dayDivider}
        <CallCardLine card={message.card} chatId={message.chatId} caller={message.senderId} ts={ts} />
      </>
    );
  }

  return (
    <>
      {dayDivider}
      <div className={`group ${first ? "fw-bubble-row fw-bubble-row-first" : "fw-bubble-row"}`} data-own={own}>
        {!own && (
          <span className="fw-bubble-avatar" aria-hidden={!last}>
            {last && (
              <button type="button" className="cursor-pointer" onClick={onOpenProfile} aria-label={friendName}>
                <PlayerAvatar uuid={friendUuid} name={friendName} size={28} />
              </button>
            )}
          </span>
        )}
        <div
          className="fw-bubble"
          data-own={own}
          data-first={first}
          data-last={last}
          data-deleted={deleted}
          title={clock}
          onContextMenu={menu && !isMobile ? menu : undefined}
          {...longPress}
        >
          {deleted ? (
            <span className="italic">{t("chat.message_deleted")}</span>
          ) : (
            <>
              {message.content}
              {message.editedAt && <span className="fw-bubble-edited">{t("chat.edited")}</span>}
            </>
          )}
        </div>
        {menu && !isMobile && (
          <button
            type="button"
            onClick={menu}
            className="fw-faint self-center bg-transparent opacity-0 transition-opacity hover:text-white focus-visible:opacity-100 group-hover:opacity-100"
            aria-label={t("moderation.more_options")}
            title={t("moderation.more_options")}
          >
            <Icon icon="solar:menu-dots-bold" className="h-4 w-4" />
          </button>
        )}
      </div>
      {last && clock && (
        <p className="fw-bubble-time fw-meta fw-faint fw-num" data-own={own}>
          {clock}
        </p>
      )}
    </>
  );
});

export function MessagesSkeleton() {
  const bubbles: { own: boolean; w: number }[] = [
    { own: false, w: 46 },
    { own: false, w: 30 },
    { own: true, w: 38 },
    { own: false, w: 55 },
    { own: true, w: 26 },
  ];
  return (
    <div className="mt-auto space-y-2 pb-6">
      {bubbles.map((b, i) => (
        <div key={i} className="fw-bubble-row" data-own={b.own}>
          {!b.own && <span className="fw-bubble-avatar" />}
          <span className="fw-skeleton block h-9" style={{ width: `${b.w}%` }} />
        </div>
      ))}
    </div>
  );
}
