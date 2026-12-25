import type { TFunction } from "i18next";
import { toLastMessage, type ChatMessage, type ChatReply, type LastMessage } from "../../../../store/chat-store";
import { isCallCard } from "../../../../lib/voice-call";

export function lastMessageText(message: LastMessage, t: TFunction): string {
  if (isCallCard(message.card)) return t("voice.card.preview");
  if (!message.content && message.imageCount > 0) return t("chat.image_preview", { count: message.imageCount });
  return message.content;
}

export function messageSummary(message: ChatMessage, t: TFunction): string {
  return lastMessageText(toLastMessage(message), t) || t("chat.message_without_text");
}

export function quoteText(reply: ChatReply, original: ChatMessage | undefined, t: TFunction): string {
  if (reply.deleted || original?.deleted) return t("chat.message_deleted");
  return original ? messageSummary(original, t) : reply.content || t("chat.message_without_text");
}
