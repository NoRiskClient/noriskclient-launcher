import { listen, type EventCallback } from "@tauri-apps/api/event";
import { useFriendsStore, type OnlineState } from "../store/friends-store";
import { useTypingStore } from "../store/typing-store";
import { chosenState } from "./friend-presence";
import type { TypingEvent } from "./typing";

export function listenAll() {
  let stopped = false;
  const offs: Array<() => void> = [];
  return {
    on: <T,>(event: string, handler: EventCallback<T>) =>
      void listen<T>(event, handler).then((off) => (stopped ? off() : offs.push(off))),
    stop: () => {
      stopped = true;
      offs.forEach((off) => off());
    },
  };
}

export function followFriends(): () => void {
  const { on, stop } = listenAll();
  const { updatePresence, loadCurrentUser } = useFriendsStore.getState();
  const typing = useTypingStore.getState();

  on("live:connected", () => void loadCurrentUser());
  on("live:disconnected", () => {
    typing.clear();
    void loadCurrentUser();
  });
  on<{ uuid: string; server?: string | null }>("friends:friend_online", ({ payload }) =>
    updatePresence(payload.uuid, { gameState: "ONLINE", ...(payload.server ? { server: payload.server } : {}) }),
  );
  on<{ uuid: string }>("friends:friend_offline", ({ payload }) => updatePresence(payload.uuid, { gameState: "OFFLINE" }));
  on<{ newState: OnlineState; user: { uuid: string } }>("friends:status_changed", ({ payload }) =>
    updatePresence(payload.user.uuid, chosenState(payload.newState)),
  );
  on<{ noriskUser?: { uuid: string }; server: string | null }>("friends:server_changed", ({ payload }) => {
    if (payload.noriskUser) updatePresence(payload.noriskUser.uuid, { server: payload.server });
  });
  on<{ userId: string; clients: string[] }>("friends:clients", ({ payload }) =>
    updatePresence(payload.userId, { clients: payload.clients }),
  );
  on<TypingEvent>("chat:user_typing", ({ payload }) => typing.apply(payload));
  on<{ chatId: string; senderId: string }>("chat:message_received", ({ payload }) =>
    typing.apply({ chatId: payload.chatId, userId: payload.senderId, typing: false }),
  );
  return stop;
}
