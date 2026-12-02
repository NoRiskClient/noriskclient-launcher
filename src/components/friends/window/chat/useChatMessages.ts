import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { useFriendsStore } from "../../../../store/friends-store";
import { findPrivateChat, messageTime, useChatStore, type ChatMessage } from "../../../../store/chat-store";
import { translateApiError } from "../../../../utils/nrc-error-translations";
import { getChatMessages, getOrCreateChat, sendChatMessage, type ChatInfo } from "../../../../services/chat-service";
import { mergeMessages, sortByTime } from "./message-rows";

const POLL_MS = 5000;
const HOVER_INTENT_MS = 120;
const loadedMessages = new Map<string, ChatMessage[]>();
const firstPages = new Map<string, Promise<ChatMessage[]>>();
let hoverTimer: ReturnType<typeof setTimeout> | undefined;

function loadFirstPage(chatId: string): Promise<ChatMessage[]> {
  const pending = firstPages.get(chatId);
  if (pending) return pending;
  const request = getChatMessages(chatId, 1)
    .then((page) => {
      const sorted = sortByTime(page.filter(Boolean));
      loadedMessages.set(chatId, sorted);
      return sorted;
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
        if (known && !loadedMessages.has(known._id)) loadFirstPage(known._id).catch(() => {});
      }, HOVER_INTENT_MS);
    },
    onPointerLeave: () => clearTimeout(hoverTimer),
  };
}

export interface ChatScrollHooks {
  beforeOlder: () => void;
  beforeNewer: () => void;
  afterSend: () => void;
}

export function useChatMessages(friendUuid: string, scroll: ChatScrollHooks) {
  const liveConnected = useFriendsStore((s) => s.liveConnected);
  const markChatRead = useChatStore((s) => s.markChatRead);
  const setLatestMessage = useChatStore((s) => s.setLatestMessage);

  const [seed] = useState(() => {
    const known = findPrivateChat(useChatStore.getState().chats, friendUuid);
    const cached = known ? loadedMessages.get(known._id) : undefined;
    return cached && known ? { chat: known, messages: cached } : null;
  });
  const [chat, setChat] = useState<ChatInfo | null>(seed?.chat ?? null);
  const [messages, setMessages] = useState<ChatMessage[]>(seed?.messages ?? []);
  const [loading, setLoading] = useState(!seed);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [loadingMore, setLoadingMore] = useState(false);
  const [hasMore, setHasMore] = useState(true);
  const [olderFailed, setOlderFailed] = useState(false);
  const [reloadKey, setReloadKey] = useState(0);
  const pageRef = useRef(1);
  const scrollRef = useRef(scroll);
  scrollRef.current = scroll;

  useEffect(() => {
    let cancelled = false;
    const known = findPrivateChat(useChatStore.getState().chats, friendUuid);
    const cached = known ? loadedMessages.get(known._id) : undefined;
    setChat(cached && known ? known : null);
    setMessages(cached ?? []);
    setLoading(!cached);
    setLoadError(null);
    setHasMore(true);
    setOlderFailed(false);
    pageRef.current = 1;

    (async () => {
      try {
        const info = known ?? (await getOrCreateChat(friendUuid));
        if (cancelled) return;
        const first = await loadFirstPage(info._id);
        if (cancelled) return;
        setChat(info);
        setMessages((prev) => mergeMessages(prev, first));
        setHasMore(first.length > 0);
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
    if (!chat) return;
    const offs = [
      listen<ChatMessage>("chat:message_received", (event) => {
        if (event.payload?.chatId !== chat._id) return;
        scrollRef.current.beforeNewer();
        setMessages((prev) => mergeMessages(prev, [event.payload]));
      }),
      listen<ChatMessage>("chat:message_updated", (event) => {
        if (event.payload?.chatId !== chat._id) return;
        setMessages((prev) => mergeMessages(prev, [event.payload]));
      }),
    ];
    return () => {
      offs.forEach((off) => off.then((fn) => fn()));
    };
  }, [chat]);

  useEffect(() => {
    if (!chat || liveConnected) return;
    let busy = false;
    const id = window.setInterval(async () => {
      if (busy || document.visibilityState !== "visible") return;
      busy = true;
      try {
        const latest = await getChatMessages(chat._id, 1);
        scrollRef.current.beforeNewer();
        setMessages((prev) => mergeMessages(prev, latest));
      } catch {
      } finally {
        busy = false;
      }
    }, POLL_MS);
    return () => window.clearInterval(id);
  }, [chat, liveConnected]);

  const newest = messages[messages.length - 1];
  useEffect(() => {
    if (!chat || !newest) return;
    setLatestMessage(chat._id, newest);
    markChatRead(chat._id, messageTime(newest));
  }, [chat, newest, setLatestMessage, markChatRead]);

  const loadMore = useCallback(async () => {
    if (!chat || loadingMore || !hasMore || olderFailed) return;
    scrollRef.current.beforeOlder();
    setLoadingMore(true);
    try {
      const next = pageRef.current + 1;
      const older = (await getChatMessages(chat._id, next)).filter(Boolean);
      scrollRef.current.beforeOlder();
      if (older.length === 0) {
        setHasMore(false);
        return;
      }
      pageRef.current = next;
      setMessages((prev) => mergeMessages(prev, older));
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
    async (content: string) => {
      if (!chat) throw new Error("The chat is not open yet");
      const sent = await sendChatMessage(chat._id, content);
      scrollRef.current.afterSend();
      setMessages((prev) => mergeMessages(prev, [sent]));
    },
    [chat],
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
  };
}
