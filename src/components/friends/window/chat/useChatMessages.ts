import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { useFriendsStore } from "../../../../store/friends-store";
import { findPrivateChat, messageTime, useChatStore, type ChatMessage, type ComputedChat, type SyncedMessages } from "../../../../store/chat-store";
import { translateApiError } from "../../../../utils/nrc-error-translations";
import {
  deleteChatMessage,
  editChatMessage,
  getChatCapabilities,
  getChatMessages,
  getOrCreateChat,
  getStoredMessages,
  markChatRead as markReadOnServer,
  setMessageReaction,
  syncChatMessages,
  type ChatCapabilities,
} from "../../../../services/chat-service";
import { onFeatureFlagsUpdated } from "../../../../services/feature-flags-service";
import { applyDelete, applySync, applyUpdate, hasReacted, leavesGap, mergeMessages, olderCursorAfter, sortByTime, withReaction } from "../../../../lib/chat-messages";
import { hasArrived, toChatMessage } from "../../../../lib/outbox";
import { sameUuid } from "../../../../lib/uuid";
import { useOutboxStore } from "../../../../store/outbox-store";

const POLL_MS = 5000;
const HOVER_INTENT_MS = 120;
const NO_CAPABILITIES: ChatCapabilities = { images: false, actions: false };
const loadedMessages = new Map<string, ChatMessage[]>();
const syncs = new Map<string, Promise<SyncedMessages>>();
let hoverTimer: ReturnType<typeof setTimeout> | undefined;

function syncMessages(chatId: string): Promise<SyncedMessages> {
  const pending = syncs.get(chatId);
  if (pending) return pending;
  const request = syncChatMessages(chatId)
    .then((synced) => {
      const reset = synced.reset || leavesGap(loadedMessages.get(chatId) ?? [], synced);
      loadedMessages.set(chatId, sortByTime(synced.messages));
      return { ...synced, reset };
    })
    .finally(() => syncs.delete(chatId));
  syncs.set(chatId, request);
  return request;
}

export function prefetchOnHover(friendUuid: string) {
  return {
    onPointerEnter: () => {
      clearTimeout(hoverTimer);
      hoverTimer = setTimeout(() => {
        const known = findPrivateChat(useChatStore.getState().chats, friendUuid);
        if (known && !loadedMessages.has(known.id)) syncMessages(known.id).catch(() => {});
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
  const offline = useFriendsStore((s) => s.offline);
  const me = useFriendsStore((s) => s.currentUser?.uuid);
  const outbox = useOutboxStore((s) => s.outgoing);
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
  const [isBehind, setIsBehind] = useState(false);
  const [olderCursor, setOlderCursor] = useState<string | null>();
  const hasMore = olderCursor !== null;
  const [olderFailed, setOlderFailed] = useState(false);
  const [reloadKey, setReloadKey] = useState(0);
  const [capabilities, setCapabilities] = useState(NO_CAPABILITIES);
  const scrollRef = useRef(scroll);
  scrollRef.current = scroll;
  const reacting = useRef(new Set<string>());

  const change = useCallback((next: (current: ChatMessage[]) => ChatMessage[]) => {
    scrollRef.current.beforeChange();
    setMessages(next);
  }, []);

  const catchUp = useCallback(
    async (chatId: string, isCurrent: () => boolean) => {
      const synced = await syncMessages(chatId);
      if (!isCurrent()) return;
      setIsBehind(false);
      change((prev) => applySync(prev, synced));
      setOlderCursor((current) => olderCursorAfter(current, synced));
    },
    [change],
  );

  useEffect(() => {
    let cancelled = false;
    const known = findPrivateChat(useChatStore.getState().chats, friendUuid);
    const cached = known ? loadedMessages.get(known.id) : undefined;
    let shown = cached !== undefined;
    setIsBehind(false);
    setChat(cached && known ? known : null);
    setMessages(cached ?? []);
    setLoading(!cached);
    setLoadError(null);
    setOlderCursor(undefined);
    setOlderFailed(false);

    (async () => {
      try {
        const info = known ?? (await getOrCreateChat(friendUuid));
        if (cancelled) return;
        const stored = shown ? null : await getStoredMessages(info.id).catch(() => null);
        if (cancelled) return;
        if (stored) {
          setChat(info);
          setMessages(sortByTime(stored.messages));
          setOlderCursor(stored.next);
          setLoading(false);
          shown = true;
        }
        const synced = await syncMessages(info.id);
        if (cancelled) return;
        setChat(info);
        setMessages((prev) => applySync(prev, synced));
        setOlderCursor(synced.next);
      } catch (e) {
        if (cancelled) return;
        if (shown) setIsBehind(true);
        else setLoadError(translateApiError(e));
      } finally {
        if (!cancelled) setLoading(false);
      }
    })();

    return () => {
      cancelled = true;
    };
  }, [friendUuid, reloadKey]);

  const reload = useCallback(() => setReloadKey((k) => k + 1), []);

  useEffect(() => {
    let stopped = false;
    let known: ChatCapabilities | undefined;
    const check = async () => {
      const current = await getChatCapabilities();
      if (stopped) return;
      const isOtherBackend = known !== undefined && known.actions !== current.actions;
      known = current;
      setCapabilities(current);
      if (!isOtherBackend) return;
      await useChatStore.getState().loadChats();
      if (!stopped) reload();
    };
    const checkQuietly = () => void check().catch(() => {});
    checkQuietly();
    const unlisten = onFeatureFlagsUpdated(checkQuietly);
    return () => {
      stopped = true;
      void unlisten.then((off) => off());
    };
  }, [friendUuid, reload]);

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
    if (!chat || (liveConnected && !isBehind)) return;
    let busy = false;
    let stopped = false;
    const id = window.setInterval(async () => {
      if (busy || document.visibilityState !== "visible") return;
      busy = true;
      try {
        await catchUp(chat.id, () => !stopped);
      } catch {
      } finally {
        busy = false;
      }
    }, POLL_MS);
    return () => {
      stopped = true;
      window.clearInterval(id);
    };
  }, [chat, liveConnected, isBehind, catchUp]);

  const wasConnected = useRef(liveConnected);
  useEffect(() => {
    const isBack = liveConnected && !wasConnected.current;
    wasConnected.current = liveConnected;
    if (!chat || !isBack) return;
    let stopped = false;
    catchUp(chat.id, () => !stopped).catch(() => !stopped && setIsBehind(true));
    return () => {
      stopped = true;
    };
  }, [chat, liveConnected, catchUp]);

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
    if (!chat || loadingMore || olderFailed || !olderCursor) return;
    scrollRef.current.beforeOlder();
    setLoadingMore(true);
    try {
      const older = await getChatMessages(chat.id, olderCursor);
      scrollRef.current.beforeOlder();
      setOlderCursor(older.next);
      setMessages((prev) => mergeMessages(prev, older.messages));
    } catch {
      scrollRef.current.beforeOlder();
      setOlderFailed(true);
    } finally {
      setLoadingMore(false);
    }
  }, [chat, loadingMore, olderCursor, olderFailed]);

  const retryOlder = useCallback(() => setOlderFailed(false), []);

  const wasOffline = useRef(offline);
  useEffect(() => {
    const isBack = wasOffline.current && !offline;
    wasOffline.current = offline;
    if (!isBack) return;
    retryOlder();
    if (loadError) reload();
  }, [offline, loadError, retryOlder, reload]);

  const send = useCallback(
    (content: string, files: File[], replyTo: ChatMessage | null) => {
      if (!chat || !me) return;
      scrollRef.current.afterSend();
      void useOutboxStore
        .getState()
        .send({ chatId: chat.id, friendUuid, senderId: me, content, files, replyTo, sentAfter: messageTime(newest) });
    },
    [chat, me, friendUuid, newest],
  );

  const chatId = chat?.id;
  useEffect(() => {
    if (!chatId) return;
    const { setOpenChat } = useOutboxStore.getState();
    setOpenChat(chatId);
    return () => setOpenChat(null);
  }, [chatId]);

  const outgoing = useMemo(() => outbox.filter((m) => m.chatId === chat?.id && sameUuid(m.senderId, me)), [outbox, chat, me]);
  useEffect(() => {
    const sent = outgoing.flatMap((m) => m.sent ?? []);
    if (sent.length) setMessages((prev) => mergeMessages(prev, sent));
    if (chatId) useOutboxStore.getState().recognize(chatId, messages);
    outgoing.filter((m) => hasArrived(m, messages)).forEach((m) => useOutboxStore.getState().discard(m.id));
  }, [chatId, outgoing, messages]);

  const waiting = useMemo(() => outgoing.filter((m) => !hasArrived(m, messages)), [outgoing, messages]);
  const shownMessages = useMemo(
    () => (waiting.length ? [...messages, ...waiting.map(toChatMessage)] : messages),
    [messages, waiting],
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
    shownMessages,
    waiting,
    offline,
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
