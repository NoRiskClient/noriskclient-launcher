import type { ChatImage, ChatMessage } from "../store/chat-store";
import { sameUuid } from "./uuid.ts";

export type Delivery = "sending" | "failed";

export interface OutgoingMessage {
  id: string;
  chatId: string;
  friendUuid: string;
  senderId: string;
  content: string;
  files: File[];
  images: ChatImage[];
  replyTo: ChatMessage | null;
  createdAt: number;
  sentAfter: number;
  delivery: Delivery;
  reason: string;
  sent: ChatMessage | null;
}

export type Draft = Pick<OutgoingMessage, "chatId" | "friendUuid" | "senderId" | "content" | "files" | "replyTo" | "sentAfter">;

export function toChatMessage(outgoing: OutgoingMessage): ChatMessage {
  const { id, chatId, senderId, content, images, replyTo, createdAt } = outgoing;
  return {
    id,
    chatId,
    senderId,
    content,
    createdAt,
    editedAt: null,
    deleted: false,
    replyTo: replyTo && { id: replyTo.id, senderId: replyTo.senderId, content: replyTo.content, deleted: false },
    reactions: [],
    images,
    card: null,
  };
}

export const hasArrived = ({ id, sent }: OutgoingMessage, messages: ChatMessage[]): boolean =>
  messages.some((m) => m.nonce === id || m.id === sent?.id);

export function findDelivered(
  outgoing: OutgoingMessage,
  messages: ChatMessage[],
  claimed: ReadonlySet<string>,
): ChatMessage | undefined {
  const { id, senderId, content, files, sentAfter } = outgoing;
  const hasSameText = (m: ChatMessage) =>
    !m.nonce && !claimed.has(m.id) && m.createdAt > sentAfter && m.content === content && sameUuid(m.senderId, senderId);
  return messages.find((m) => m.nonce === id) ?? (files.length ? undefined : messages.find(hasSameText));
}

export function createLine() {
  const lines = new Map<string, Promise<void>>();
  return (key: string, job: () => Promise<void>): Promise<void> => {
    const next = (lines.get(key) ?? Promise.resolve()).then(job, job);
    lines.set(key, next);
    return next;
  };
}
