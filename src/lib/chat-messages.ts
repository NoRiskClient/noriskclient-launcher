import type { ChatMessage } from "../store/chat-store";
import { sameUuid } from "./uuid.ts";
import { isCallCard } from "./voice-call.ts";

export const QUICK_REACTIONS = ["\u{1F44D}", "\u{2764}\u{FE0F}", "\u{1F602}", "\u{1F62E}", "\u{1F622}", "\u{1F525}"];

export type MessageActionId = "reply" | "react" | "copy" | "edit" | "delete" | "report";

export function messageActions(message: ChatMessage, own: boolean, backendActions: boolean): MessageActionId[] {
  if (message.deleted) return [];
  const call = isCallCard(message.card);
  const allowed: Record<MessageActionId, boolean> = {
    reply: backendActions,
    react: backendActions,
    copy: !call,
    edit: backendActions && own && !call,
    delete: backendActions && own,
    report: !own && !call,
  };
  return (Object.keys(allowed) as MessageActionId[]).filter((id) => allowed[id]);
}

export function lastEditable(messages: ChatMessage[], me: string | undefined): ChatMessage | undefined {
  return [...messages].reverse().find((m) => messageActions(m, sameUuid(m.senderId, me), true).includes("edit"));
}

function requote(messages: ChatMessage[], id: string, content: string, deleted: boolean): ChatMessage[] {
  return messages.map((m) => (m.replyTo?.id === id ? { ...m, replyTo: { ...m.replyTo, content, deleted } } : m));
}

export function applyUpdate(messages: ChatMessage[], updated: ChatMessage): ChatMessage[] {
  const replaced = messages.map((m) => (m.id === updated.id ? updated : m));
  return requote(replaced, updated.id, updated.content, updated.deleted);
}

export function applyDelete(messages: ChatMessage[], id: string): ChatMessage[] {
  const emptied = messages.map((m) =>
    m.id === id ? { ...m, content: "", deleted: true, reactions: [], images: [], card: null } : m,
  );
  return requote(emptied, id, "", true);
}

export function hasReacted(message: ChatMessage, emoji: string, user: string | undefined): boolean {
  return message.reactions.some((r) => r.emoji === emoji && r.users.some((u) => sameUuid(u, user)));
}

export function withReaction(message: ChatMessage, emoji: string, user: string, on: boolean): ChatMessage {
  if (message.deleted || hasReacted(message, emoji, user) === on) return message;
  const known = message.reactions.some((r) => r.emoji === emoji);
  const reactions = known ? message.reactions : [...message.reactions, { emoji, users: [] }];
  return {
    ...message,
    reactions: reactions
      .map((r) => {
        if (r.emoji !== emoji) return r;
        return { emoji, users: on ? [...r.users, user] : r.users.filter((u) => !sameUuid(u, user)) };
      })
      .filter((r) => r.users.length > 0),
  };
}
