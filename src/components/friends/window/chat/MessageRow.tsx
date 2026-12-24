import { memo, type MouseEvent } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import type { FriendsFriendUser } from "../../../../store/friends-store";
import type { ChatImage, ChatMessage } from "../../../../store/chat-store";
import { imageBox } from "../../../../lib/chat-images";
import { splitLinks } from "../../../../lib/text-links";
import { openExternalUrl } from "../../../../services/tauri-service";
import { PlayerAvatar } from "../PlayerAvatar";
import { formatClock, formatDayLabel } from "../time";
import { isMobile } from "../../../../lib/platform";
import { useLongPress } from "../../../../hooks/useLongPress";
import { isCallCard } from "../../../../lib/voice-call";
import { CallCardLine } from "../../../voice/CallCardLine";
import { messageActions, type MessageActionId } from "../../../../lib/chat-messages";
import type { Delivery } from "../../../../lib/outbox";
import { DeliveryNote } from "./DeliveryNote";
import { MessageActionBar, MessageQuote, MessageReactions } from "./MessageExtras";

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
  delivery?: Delivery;
  reason?: string;
  original: ChatMessage | undefined;
  ts: number;
  newDay: boolean;
  first: boolean;
  last: boolean;
  own: boolean;
  targeted: boolean;
  me: string | undefined;
  friendUuid: string;
  friendName: string;
  backendActions: boolean;
  onOpenProfile: () => void;
  onAction: (id: MessageActionId, message: ChatMessage) => void;
  onMenu: (message: ChatMessage, event?: MouseEvent) => void;
  onReact: (message: ChatMessage, emoji: string) => void;
  onJump: (messageId: string) => void;
}

export const MessageRow = memo(function MessageRow({
  message,
  delivery,
  reason = "",
  original,
  ts,
  newDay,
  first,
  last,
  own,
  targeted,
  me,
  friendUuid,
  friendName,
  backendActions,
  onOpenProfile,
  onAction,
  onMenu,
  onReact,
  onJump,
}: MessageRowProps) {
  const { t } = useTranslation();
  const clock = formatClock(ts);
  const deleted = message.deleted;
  const actions = delivery ? [] : messageActions(message, own, backendActions);
  const menu = actions.length > 0 ? (event?: MouseEvent) => onMenu(message, event) : undefined;
  const longPress = useLongPress(isMobile && menu ? () => menu() : undefined);
  const menuTriggers = { onContextMenu: isMobile ? undefined : menu, ...longPress };
  const showBar = backendActions && !!menu && !isMobile;
  const frame = {
    "data-message-id": message.id,
    "data-own": own,
    tabIndex: showBar ? 0 : undefined,
  };
  const bar = showBar && (
    <MessageActionBar actions={actions} onAction={(id) => onAction(id, message)} onMenu={menu} />
  );
  const reactions = backendActions && (
    <MessageReactions message={message} me={me} friendName={friendName} onToggle={onReact} />
  );

  const dayDivider = newDay && ts > 0 && (
    <div className="fw-divider" role="separator">
      <span className="fw-label">{formatDayLabel(ts, t)}</span>
    </div>
  );

  if (isCallCard(message.card)) {
    return (
      <>
        {dayDivider}
        <div className="fw-message fw-message-call" data-targeted={targeted} {...frame} {...menuTriggers}>
          <CallCardLine card={message.card} chatId={message.chatId} caller={message.senderId} ts={ts} />
          {reactions}
          {bar}
        </div>
      </>
    );
  }

  return (
    <>
      {dayDivider}
      <div className={`group ${first ? "fw-bubble-row fw-bubble-row-first" : "fw-bubble-row"}`} data-own={own} data-targeted={targeted}>
        {!own && (
          <span className="fw-bubble-avatar" aria-hidden={!last}>
            {last && (
              <button type="button" className="cursor-pointer" onClick={onOpenProfile} aria-label={friendName}>
                <PlayerAvatar uuid={friendUuid} name={friendName} size={28} />
              </button>
            )}
          </span>
        )}
        <div className="fw-message fw-message-bubble" {...frame}>
          {backendActions && !deleted && message.replyTo && (
            <MessageQuote reply={message.replyTo} original={original} me={me} friendName={friendName} onJump={onJump} />
          )}
          <div
            className="fw-bubble"
            data-own={own}
            data-first={first}
            data-last={last}
            data-deleted={deleted}
            data-delivery={delivery}
            title={clock}
            {...menuTriggers}
          >
            {deleted ? (
              <span className="italic">{t("chat.message_deleted")}</span>
            ) : (
              <>
                {message.images.length > 0 && <MessageImages images={message.images} />}
                <MessageText content={message.content} />
                {message.editedAt && <span className="fw-bubble-edited">{t("chat.edited")}</span>}
              </>
            )}
          </div>
          {reactions}
          {bar}
        </div>
        {menu && !isMobile && !backendActions && (
          <button
            type="button"
            onClick={menu}
            className="fw-faint self-center bg-transparent opacity-0 transition-opacity hover:text-white focus-visible:opacity-100 group-hover:opacity-100"
            aria-label={t("moderation.more_options")}
          >
            <Icon icon="solar:menu-dots-bold" className="h-4 w-4" />
          </button>
        )}
      </div>
      {delivery === "failed" && <DeliveryNote id={message.id} reason={reason} />}
      {last && clock && delivery !== "failed" && (
        <p className="fw-bubble-time fw-meta fw-faint fw-num" data-own={own}>
          {clock}
        </p>
      )}
    </>
  );
});

function MessageText({ content }: { content: string }) {
  return splitLinks(content).map((part, i) =>
    part.isLink ? (
      <a
        key={i}
        className="fw-link"
        href={part.text}
        onClick={(event) => {
          event.preventDefault();
          openExternalUrl(part.text).catch(() => {});
        }}
      >
        {part.text}
      </a>
    ) : (
      part.text
    ),
  );
}

const IMAGE_MAX_PX = 240;

function MessageImages({ images }: { images: ChatImage[] }) {
  const { t } = useTranslation();
  const max = images.length > 1 ? IMAGE_MAX_PX / 2 : IMAGE_MAX_PX;
  return (
    <span className="fw-bubble-images" data-single={images.length === 1}>
      {images.map((image) => {
        const box = imageBox(image.width, image.height, max);
        return (
          <button
            key={image.url}
            type="button"
            className="fw-bubble-image"
            onClick={() => openExternalUrl(image.url).catch(() => {})}
            aria-label={t("chat.open_image")}
          >
            <img src={image.previewUrl} width={box.width} height={box.height} alt="" loading="lazy" draggable={false} />
          </button>
        );
      })}
    </span>
  );
}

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
