import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { useFriendsStore } from "../../../../store/friends-store";
import { findPrivateChat, messageTime, useChatStore, type ChatMessage, type ComputedChat, type MessagePage } from "../../../../store/chat-store";
import { translateApiError } from "../../../../utils/nrc-error-translations";
import {
  deleteChatMessage,
  editChatMessage,
  getChatCapabilities,
  getChatMessages,
  getOrCreateChat,
  markChatRead as markReadOnServer,
  sendChatImages,
  sendChatMessage,
  setMessageReaction,
  type ChatCapabilities,
} from "../../../../services/chat-service";
import { applyDelete, applyUpdate, hasReacted, withReaction } from "../../../../lib/chat-messages";
import { toUpload } from "../../../../lib/chat-images";
import { mergeMessages, sortByTime } from "./message-rows";

const POLL_MS = 5000;
const HOVER_INTENT_MS = 120;
const NO_CAPABILITIES: ChatCapabilities = { images: false, actions: false };
const loadedMessages = new Map<string, ChatMessage[]>();
const firstPages = new Map<string, Promise<MessagePage>>();
let hoverTimer: ReturnType<typeof setTimeout> | undefined;

function loadFirstPage(chatId: string): Promise<MessagePage> {
  const pending = firstPages.get(chatId);
  if (pending) return pending;
  const request = getChatMessages(chatId)
    .then((page) => {
      const messages = sortByTime(page.messages);
      loadedMessages.set(chatId, messages);
      return { messages, next: page.next };
    })
    .finally(() => firstPages.delete(chatId));
  firstPages.set(chatId, request);
  return request;
}

export function prefetchOnHover(friendUuid: string) {
  return {
    onPointerEnter: () => {
      clearTimeout(hoverTimer);
      hoverTimer = setTimeout(() => {
        const known = findPrivateChat(useChatStore.getState().chats, friendUuid);
        if (known && !loadedMessages.has(known.id)) loadFirstPage(known.id).catch(() => {});
      }, HOVER_INTENT_MS);
    },
    onPointerLeave: () => clearTimeout(hoverTimer),
  };
}

export interface ChatScrollHooks {
  beforeOlder: () => void;
  beforeChange: () => void;
  afterSend: () => void;
}

export type ChatMessages = ReturnType<typeof useChatMessages>;

export function useChatMessages(friendUuid: string, scroll: ChatScrollHooks) {
  const liveConnected = useFriendsStore((s) => s.liveConnected);
  const markChatRead = useChatStore((s) => s.markChatRead);
  const setLatestMessage = useChatStore((s) => s.setLatestMessage);

  const [seed] = useState(() => {
    const known = findPrivateChat(useChatStore.getState().chats, friendUuid);
    const cached = known ? loadedMessages.get(known.id) : undefined;
    return cached && known ? { chat: known, messages: cached } : null;
  });
  const [chat, setChat] = useState<ComputedChat | null>(seed?.chat ?? null);
  const [messages, setMessages] = useState<ChatMessage[]>(seed?.messages ?? []);
  const [loading, setLoading] = useState(!seed);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [loadingMore, setLoadingMore] = useState(false);
  const [hasMore, setHasMore] = useState(true);
  const [olderFailed, setOlderFailed] = useState(false);
  const [reloadKey, setReloadKey] = useState(0);
  const [capabilities, setCapabilities] = useState(NO_CAPABILITIES);
  const cursorRef = useRef<string | null>(null);
  const scrollRef = useRef(scroll);
  scrollRef.current = scroll;
  const reacting = useRef(new Set<string>());

  const change = useCallback((next: (current: ChatMessage[]) => ChatMessage[]) => {
    scrollRef.current.beforeChange();
    setMessages(next);
  }, []);

  useEffect(() => {
    let cancelled = false;
    const known = findPrivateChat(useChatStore.getState().chats, friendUuid);
    const cached = known ? loadedMessages.get(known.id) : undefined;
    setChat(cached && known ? known : null);
    setMessages(cached ?? []);
    setLoading(!cached);
    setLoadError(null);
    setHasMore(true);
    setOlderFailed(false);
    cursorRef.current = null;

    (async () => {
      try {
        const info = known ?? (await getOrCreateChat(friendUuid));
        if (cancelled) return;
        const first = await loadFirstPage(info.id);
        if (cancelled) return;
        setChat(info);
        setMessages((prev) => mergeMessages(prev, first.messages));
        cursorRef.current = first.next;
        setHasMore(first.next !== null);
      } catch (e) {
        if (!cancelled) setLoadError(translateApiError(e));
      } finally {
        if (!cancelled) setLoading(false);
      }
    })();

    return () => {
      cancelled = true;
    };
  }, [friendUuid, reloadKey]);

  useEffect(() => {
    let cancelled = false;
    getChatCapabilities()
      .then((current) => !cancelled && setCapabilities(current))
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [friendUuid]);

  useEffect(() => {
    if (!chat) return;
    const offs = [
      listen<ChatMessage>("chat:message_received", (event) => {
        if (event.payload?.chatId === chat.id) change((prev) => mergeMessages(prev, [event.payload]));
      }),
      listen<ChatMessage>("chat:message_updated", (event) => {
        if (event.payload?.chatId === chat.id) change((prev) => applyUpdate(prev, event.payload));
      }),
      listen<{ chatId: string; id: string }>("chat:message_deleted", (event) => {
        if (event.payload?.chatId === chat.id) change((prev) => applyDelete(prev, event.payload.id));
      }),
    ];
    return () => {
      offs.forEach((off) => off.then((fn) => fn()));
    };
  }, [chat, change]);

  useEffect(() => {
    if (!chat || liveConnected) return;
    let busy = false;
    const id = window.setInterval(async () => {
      if (busy || document.visibilityState !== "visible") return;
      busy = true;
      try {
        const latest = await getChatMessages(chat.id);
        change((prev) => mergeMessages(prev, latest.messages));
      } catch {
      } finally {
        busy = false;
      }
    }, POLL_MS);
    return () => window.clearInterval(id);
  }, [chat, liveConnected, change]);

  const newest = messages[messages.length - 1];
  useEffect(() => {
    if (!chat || !newest) return;
    setLatestMessage(chat.id, newest);
    markChatRead(chat.id, messageTime(newest));
  }, [chat, newest, setLatestMessage, markChatRead]);

  const newestId = newest?.id;
  useEffect(() => {
    if (chat && newestId) markReadOnServer(chat.id, newestId).catch(() => {});
  }, [chat, newestId]);

  const loadMore = useCallback(async () => {
    const cursor = cursorRef.current;
    if (!chat || loadingMore || !hasMore || olderFailed || cursor === null) return;
    scrollRef.current.beforeOlder();
    setLoadingMore(true);
    try {
      const older = await getChatMessages(chat.id, cursor);
      scrollRef.current.beforeOlder();
      cursorRef.current = older.next;
      setHasMore(older.next !== null);
      setMessages((prev) => mergeMessages(prev, older.messages));
    } catch {
      scrollRef.current.beforeOlder();
      setOlderFailed(true);
    } finally {
      setLoadingMore(false);
    }
  }, [chat, loadingMore, hasMore, olderFailed]);

  const retryOlder = useCallback(() => setOlderFailed(false), []);
  const reload = useCallback(() => setReloadKey((k) => k + 1), []);

  const send = useCallback(
    async (content: string, images: File[], replyTo: string | null) => {
      if (!chat) throw new Error("The chat is not open yet");
      const sent = images.length
        ? await sendChatImages(chat.id, content, replyTo, await Promise.all(images.map(toUpload)))
        : await sendChatMessage(chat.id, content, replyTo);
      scrollRef.current.afterSend();
      setMessages((prev) => mergeMessages(prev, [sent]));
    },
    [chat],
  );

  const edit = useCallback(
    async (messageId: string, content: string) => {
      const edited = await editChatMessage(messageId, content);
      change((prev) => applyUpdate(prev, edited));
    },
    [change],
  );

  const remove = useCallback(
    async (messageId: string) => {
      await deleteChatMessage(messageId);
      change((prev) => applyDelete(prev, messageId));
    },
    [change],
  );

  const toggleReaction = useCallback(
    async (message: ChatMessage, emoji: string) => {
      const me = useFriendsStore.getState().currentUser?.uuid;
      const key = `${message.id} ${emoji}`;
      if (!me || reacting.current.has(key)) return;
      const add = !hasReacted(message, emoji, me);
      const show = (on: boolean) =>
        change((prev) => prev.map((m) => (m.id === message.id ? withReaction(m, emoji, me, on) : m)));
      reacting.current.add(key);
      show(add);
      try {
        await setMessageReaction(message.id, emoji, add);
      } catch (e) {
        show(!add);
        throw e;
      } finally {
        reacting.current.delete(key);
      }
    },
    [change],
  );

  return {
    chat,
    messages,
    loading,
    loadError,
    reload,
    loadingMore,
    hasMore,
    olderFailed,
    loadMore,
    retryOlder,
    send,
    edit,
    remove,
    toggleReaction,
    capabilities,
  };
}
