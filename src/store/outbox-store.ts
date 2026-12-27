import { create } from "zustand";
import { getChatMessages, sendChatImages, sendChatMessage } from "../services/chat-service";
import { toUpload } from "../lib/chat-images";
import { createLine, findDelivered, type Draft, type OutgoingMessage } from "../lib/outbox";
import { isConnectionProblem } from "../lib/connection";
import { translateApiError } from "../utils/nrc-error-translations";
import { toast } from "../components/ui/GlobalToaster";
import i18n from "../i18n/i18n";
import { sameUuid } from "../lib/uuid";
import { useFriendsStore } from "./friends-store";
import type { ChatImage, ChatMessage } from "./chat-store";
import { accountScope } from "../lib/account-scope";

interface OutboxState {
  outgoing: OutgoingMessage[];
  openChatId: string | null;
  setOpenChat: (chatId: string | null) => void;
  send: (draft: Draft) => Promise<void>;
  retry: (id: string) => Promise<void>;
  recognize: (chatId: string, messages: ChatMessage[]) => void;
  discard: (id: string) => void;
}

const inLine = createLine();
const delivered = new Set<string>();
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

async function repost(outgoing: OutgoingMessage): Promise<ChatMessage> {
  const { messages } = await getChatMessages(outgoing.chatId);
  return findDelivered(outgoing, messages, delivered) ?? post(outgoing);
}

function announceUndelivered(friendUuid: string) {
  const friend = useFriendsStore.getState().friends.find((f) => sameUuid(f.uuid, friendUuid));
  toast.error(friend ? i18n.t("chat.not_sent_to", { name: friend.username }) : i18n.t("chat.not_sent"));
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
    if (get().openChatId !== failed.chatId) announceUndelivered(failed.friendUuid);
  };

  const arrive = (id: string, sent: ChatMessage) => {
    delivered.add(sent.id);
    update(id, { sent, delivery: "sending", reason: "" });
  };

  const deliver = (outgoing: OutgoingMessage, request: (outgoing: OutgoingMessage) => Promise<ChatMessage>) =>
    inLine(outgoing.chatId, async () => {
      const current = get().outgoing.find((m) => m.id === outgoing.id);
      if (!current || !isWaiting(current)) return;
      try {
        arrive(outgoing.id, await request(outgoing));
      } catch (e) {
        fail(outgoing, e);
      }
    });

  return {
    outgoing: [],
    openChatId: null,

    setOpenChat: (openChatId) => set({ openChatId }),

    send: async (draft) => {
      const outgoing: OutgoingMessage = {
        ...draft,
        id: `local-${crypto.randomUUID()}`,
        images: await Promise.all(draft.files.map(toLocalImage)),
        createdAt: Date.now(),
        delivery: "sending",
        reason: "",
        sent: null,
      };
      set((s) => ({ outgoing: [...s.outgoing, outgoing] }));
      await deliver(outgoing, post);
    },

    retry: async (id) => {
      const outgoing = get().outgoing.find((m) => m.id === id);
      if (outgoing?.delivery !== "failed") return;
      update(id, { delivery: "sending", reason: "" });
      await deliver(outgoing, repost);
    },

    recognize: (chatId, messages) => {
      for (const failed of get().outgoing.filter((m) => m.chatId === chatId && m.delivery === "failed")) {
        const sent = findDelivered(failed, messages, delivered);
        if (sent) arrive(failed.id, sent);
      }
    },

    discard: (id) => {
      get()
        .outgoing.find((m) => m.id === id)
        ?.images.forEach((image) => URL.revokeObjectURL(image.url));
      set((s) => ({ outgoing: s.outgoing.filter((m) => m.id !== id) }));
    },
  };
});

accountScope.onChange(() =>
  useOutboxStore.setState(({ outgoing }) => ({
    outgoing: outgoing.map((m) => (isWaiting(m) ? { ...m, delivery: "failed" } : m)),
  })),
);
