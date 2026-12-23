import { useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen, type EventCallback, type UnlistenFn } from "@tauri-apps/api/event";
import { useFriendsStore, type OnlineState } from "../store/friends-store";
import { useChatStore } from "../store/chat-store";
import { toast } from "../components/ui/GlobalToaster";
import i18n from "../i18n/i18n";

interface FriendOnlinePayload {
  uuid: string;
  username: string;
  state: OnlineState;
  server?: string;
}

interface FriendStateChangedPayload {
  newState: OnlineState;
  user: {
    uuid: string;
    ign: string;
  };
}

interface ChatMessagePayload {
  chatId: string;
  senderId: string;
  content: string;
}

interface ServerChangedPayload {
  noriskUser: {
    uuid: string;
    ign: string;
  };
  server: string | null;
}

interface FriendRequestPayload {
  friendRequest?: {
    sender: string;
    receiver: string;
  };
  users?: Array<{
    uuid: string;
    ign: string;
  }>;
}

let liveCalls: Promise<unknown> = Promise.resolve();
const inOrder = (command: "connect_live" | "disconnect_live") =>
  (liveCalls = liveCalls.then(() => invoke(command)).catch((e) => console.warn(`[Live] ${command} failed`, e)));

export function useLiveConnection(accountId: string | null | undefined) {
  useEffect(() => {
    if (!accountId) return;
    let stopped = false;
    const unlisteners: UnlistenFn[] = [];
    const on = <T,>(event: string, handler: EventCallback<T>) =>
      void listen<T>(event, handler).then((unlisten) => (stopped ? unlisten() : unlisteners.push(unlisten)));

    on("live:connected", () => useFriendsStore.getState().setLiveConnected(true));
    on("live:disconnected", () => useFriendsStore.getState().setLiveConnected(false));
    on<FriendOnlinePayload>(
      "friends:friend_online",
      (event) => {
        const store = useFriendsStore.getState();
        const friend = store.friends.find(f => f.uuid === event.payload.uuid);
        const username = event.payload.username || friend?.username || "Friend";
        store.updateFriendState(event.payload.uuid, "ONLINE", event.payload.server);
        toast.player(i18n.t('friends.notifications.online', { username }), event.payload.uuid);
      }
    );

    on<FriendOnlinePayload>(
      "friends:friend_offline",
      (event) => {
        const store = useFriendsStore.getState();
        const friend = store.friends.find(f => f.uuid === event.payload.uuid);
        const username = event.payload.username || friend?.username || "Friend";
        store.updateFriendState(event.payload.uuid, "OFFLINE", undefined);
        toast.player(i18n.t('friends.notifications.offline', { username }), event.payload.uuid);
      }
    );

    on<FriendStateChangedPayload>(
      "friends:status_changed",
      (event) => {
        useFriendsStore.getState().updateFriendState(event.payload.user.uuid, event.payload.newState, undefined);
      }
    );

    on<ServerChangedPayload>(
      "friends:server_changed",
      (event) => {
        const uuid = event.payload.noriskUser?.uuid;
        const username = event.payload.noriskUser?.ign;
        const server = event.payload.server;

        if (!uuid) return;

        const store = useFriendsStore.getState();
        const friend = store.friends.find(f => f.uuid === uuid);

        if (friend) {
          store.updateFriendState(uuid, friend.state, server ?? undefined);
        }

        if (server) {
          const displayName = username || friend?.username || "Friend";
          toast.player(i18n.t('friends.notifications.playing_on', { name: displayName, server }), uuid);
        }
      }
    );

    on<FriendRequestPayload>(
      "friends:request_received",
      (event) => {
        const store = useFriendsStore.getState();
        store.loadPendingRequests();
        const senderUuid = event.payload.friendRequest?.sender;
        const senderUser = event.payload.users?.find(u => u.uuid === senderUuid);
        if (senderUser && senderUuid !== store.currentUser?.uuid) {
          toast.player(i18n.t('friends.notifications.friend_request', { name: senderUser.ign }), senderUuid);
        }
      }
    );

    on(
      "friends:request_accepted",
      () => {
        const store = useFriendsStore.getState();
        store.loadFriends(true);
        store.loadPendingRequests();
      }
    );

    on<ChatMessagePayload>(
      "chat:message_received",
      async (event) => {
        await useChatStore.getState().loadChats();
        if (!useChatStore.getState().chats.some((chat) => chat.id === event.payload.chatId)) return;

        const store = useFriendsStore.getState();
        const senderId = event.payload.senderId;
        const content = event.payload.content || "New message";

        if (senderId === store.currentUser?.uuid) return;
        if (store.activeChatFriend?.uuid === senderId) return;

        const friend = store.friends.find(f => f.uuid === senderId);
        const senderName = friend?.username || "Someone";
        const preview = content.slice(0, 50) + (content.length > 50 ? "..." : "");

        toast.player(i18n.t('friends.notifications.chat_preview', { name: senderName, message: preview }), senderId);
      }
    );

    void inOrder("connect_live");

    return () => {
      stopped = true;
      unlisteners.forEach((unlisten) => unlisten());
      void inOrder("disconnect_live");
      useFriendsStore.getState().setLiveConnected(false);
    };
  }, [accountId]);
}
