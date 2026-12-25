import { create } from "zustand";
import { sendChatImages, sendChatMessage } from "../services/chat-service";
import { toUpload } from "../lib/chat-images";
import { createLine, type OutgoingMessage } from "../lib/outbox";
import { isConnectionProblem } from "../lib/connection";
import { translateApiError } from "../utils/nrc-error-translations";
import type { ChatImage, ChatMessage } from "./chat-store";

interface OutboxState {
  outgoing: OutgoingMessage[];
  send: (chatId: string, senderId: string, content: string, files: File[], replyTo: ChatMessage | null) => Promise<void>;
  retry: (id: string) => Promise<void>;
  discard: (id: string) => void;
}

const inLine = createLine();
const isWaiting = (m: OutgoingMessage) => m.delivery === "sending" && !m.sent;

async function toLocalImage(file: File): Promise<ChatImage> {
  const url = URL.createObjectURL(file);
  const size = await createImageBitmap(file).catch(() => null);
  const image = { url, previewUrl: url, width: size?.width ?? 0, height: size?.height ?? 0 };
  size?.close();
  return image;
}

async function post({ id, chatId, content, files, replyTo }: OutgoingMessage): Promise<ChatMessage> {
  const message = { content, replyTo: replyTo?.id ?? null, nonce: id };
  return files.length
    ? sendChatImages(chatId, message, await Promise.all(files.map(toUpload)))
    : sendChatMessage(chatId, message);
}

export const useOutboxStore = create<OutboxState>((set, get) => {
  const update = (id: string, change: Partial<OutgoingMessage>) =>
    set((s) => ({ outgoing: s.outgoing.map((m) => (m.id === id ? { ...m, ...change } : m)) }));

  const fail = (failed: OutgoingMessage, error: unknown) => {
    const takesAll = isConnectionProblem(error);
    const reason = translateApiError(error, "");
    set((s) => ({
      outgoing: s.outgoing.map((m) =>
        m.id === failed.id || (takesAll && isWaiting(m) && m.chatId === failed.chatId)
          ? { ...m, delivery: "failed", reason }
          : m,
      ),
    }));
  };

  const deliver = (outgoing: OutgoingMessage) =>
    inLine(outgoing.chatId, async () => {
      const current = get().outgoing.find((m) => m.id === outgoing.id);
      if (!current || !isWaiting(current)) return;
      try {
        update(outgoing.id, { sent: await post(outgoing) });
      } catch (e) {
        fail(outgoing, e);
      }
    });

  return {
    outgoing: [],

    send: async (chatId, senderId, content, files, replyTo) => {
      const outgoing: OutgoingMessage = {
        id: `local-${crypto.randomUUID()}`,
        chatId,
        senderId,
        content,
        files,
        images: await Promise.all(files.map(toLocalImage)),
        replyTo,
        createdAt: Date.now(),
        delivery: "sending",
        reason: "",
        sent: null,
      };
      set((s) => ({ outgoing: [...s.outgoing, outgoing] }));
      await deliver(outgoing);
    },

    retry: async (id) => {
      const outgoing = get().outgoing.find((m) => m.id === id);
      if (outgoing?.delivery !== "failed") return;
      update(id, { delivery: "sending", reason: "" });
      await deliver(outgoing);
    },

    discard: (id) => {
      get()
        .outgoing.find((m) => m.id === id)
        ?.images.forEach((image) => URL.revokeObjectURL(image.url));
      set((s) => ({ outgoing: s.outgoing.filter((m) => m.id !== id) }));
    },
  };
});
