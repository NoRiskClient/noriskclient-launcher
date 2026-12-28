import type { MouseEvent } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import type { ChatMessage, ChatReply } from "../../../../store/chat-store";
import { hasReacted, QUICK_REACTIONS, type MessageActionId } from "../../../../lib/chat-messages";
import { sameUuid } from "../../../../lib/uuid";
import { actionItems } from "./message-action-items";
import { quoteText } from "./last-message";
import { PlayerAvatar } from "../PlayerAvatar";

const QUOTE_AVATAR_PX = 16;
const BAR_ACTIONS: MessageActionId[] = ["reply", "react", "edit", "delete"];

export function MessageActionBar({
  actions,
  onAction,
  onMenu,
}: {
  actions: MessageActionId[];
  onAction: (id: MessageActionId) => void;
  onMenu: (event: MouseEvent) => void;
}) {
  const { t } = useTranslation();
  const shown = actions.filter((id) => BAR_ACTIONS.includes(id));
  return (
    <div className="fw-message-bar" role="toolbar" aria-label={t("moderation.more_options")}>
      {actionItems(shown, t, onAction).map((item) => (
        <button
          key={item.id}
          type="button"
          className="fw-icon-btn"
          data-danger={item.destructive}
          onClick={() => item.onClick(null)}
          aria-label={item.label}
        >
          <Icon icon={item.icon} className="h-3.5 w-3.5" />
        </button>
      ))}
      {shown.length < actions.length && (
        <button
          type="button"
          className="fw-icon-btn"
          onClick={onMenu}
          aria-label={t("moderation.more_options")}
        >
          <Icon icon="solar:menu-dots-bold" className="h-3.5 w-3.5" />
        </button>
      )}
    </div>
  );
}

export function MessageQuote({
  reply,
  original,
  me,
  friendName,
  onJump,
}: {
  reply: ChatReply;
  original: ChatMessage | undefined;
  me: string | undefined;
  friendName: string;
  onJump: (messageId: string) => void;
}) {
  const { t } = useTranslation();
  const name = sameUuid(reply.senderId, me) ? t("chat.you") : friendName;
  return (
    <button type="button" className="fw-quote" disabled={!original} onClick={() => onJump(reply.id)}>
      <PlayerAvatar uuid={reply.senderId} name={name} size={QUOTE_AVATAR_PX} />
      <span className="fw-quote-name">{name}</span>
      <span className="fw-quote-text" data-deleted={reply.deleted || original?.deleted}>
        {quoteText(reply, original, t)}
      </span>
    </button>
  );
}

export function MessageReactions({
  message,
  me,
  friendName,
  onToggle,
}: {
  message: ChatMessage;
  me: string | undefined;
  friendName: string;
  onToggle: (message: ChatMessage, emoji: string) => void;
}) {
  const { t } = useTranslation();
  if (message.reactions.length === 0) return null;
  return (
    <div className="fw-reactions">
      {message.reactions.map(({ emoji, users }) => (
        <button
          key={emoji}
          type="button"
          className="fw-reaction"
          aria-pressed={hasReacted(message, emoji, me)}
          title={users.map((user) => (sameUuid(user, me) ? t("chat.you") : friendName)).join(", ")}
          onClick={() => onToggle(message, emoji)}
        >
          <span className="fw-emoji">{emoji}</span>
          <span className="fw-num">{users.length}</span>
        </button>
      ))}
    </div>
  );
}

export function ReactionPicker({
  message,
  me,
  onPick,
}: {
  message: ChatMessage;
  me: string | undefined;
  onPick: (emoji: string) => void;
}) {
  return (
    <div className="flex justify-between">
      {QUICK_REACTIONS.map((emoji) => (
        <button
          key={emoji}
          type="button"
          className="fw-icon-btn fw-emoji fw-reaction-option"
          data-active={hasReacted(message, emoji, me)}
          onClick={() => onPick(emoji)}
          aria-label={emoji}
        >
          {emoji}
        </button>
      ))}
    </div>
  );
}
