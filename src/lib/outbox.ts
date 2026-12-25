import type { ChatImage, ChatMessage } from "../store/chat-store";

export type Delivery = "sending" | "failed";

export interface OutgoingMessage {
  id: string;
  chatId: string;
  senderId: string;
  content: string;
  files: File[];
  images: ChatImage[];
  replyTo: ChatMessage | null;
  createdAt: number;
  delivery: Delivery;
  reason: string;
  sent: ChatMessage | null;
}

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

export function createLine() {
  const lines = new Map<string, Promise<void>>();
  return (key: string, job: () => Promise<void>): Promise<void> => {
    const next = (lines.get(key) ?? Promise.resolve()).then(job, job);
    lines.set(key, next);
    return next;
  };
}
