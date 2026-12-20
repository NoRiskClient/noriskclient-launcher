import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow, Window } from "@tauri-apps/api/window";
import { isMobile } from "../../lib/platform";
import { useFriendsStore } from "../../store/friends-store";
import { findPrivateChat, useChatStore } from "../../store/chat-store";
import { useVoiceStore } from "../../store/voice-store";
import { canWatch } from "../../lib/share";
import { callForChat, callOnThisDevice, formatCallDuration, isHeardSpeaking, stageShown, type CallView } from "../../lib/voice-call";
import { sameUuid } from "../../lib/uuid";

export function usePlayerName(uuid: string | null | undefined): string {
  return useFriendsStore((s) => {
    if (!uuid) return "";
    if (sameUuid(s.currentUser?.uuid, uuid)) return s.currentUser?.username ?? "";
    return s.friends.find((f) => sameUuid(f.uuid, uuid))?.username ?? "";
  });
}

export function useFriendChatId(friendUuid: string): string | null {
  return useChatStore((s) => findPrivateChat(s.chats, friendUuid)?._id ?? null);
}

export function useFriendCall(friendUuid: string): CallView | null {
  const chatId = useFriendChatId(friendUuid);
  const view = useVoiceStore((s) => s.view);
  const chatCalls = useVoiceStore((s) => s.chatCalls);
  if (!view.me) return null;
  return callForChat(view, chatId ?? "", [view.me, friendUuid], chatCalls);
}

export function useChatCallState(friendUuid: string): { call: CallView | null; shown: boolean; confirmed: boolean; ringing: boolean } {
  const call = useFriendCall(friendUuid);
  const dialing = useVoiceStore((s) => s.view.phase === "dialing" && sameUuid(s.dialingPeer, friendUuid));
  const waiting = useVoiceStore((s) => s.view.waiting);
  return { call, shown: stageShown(call, dialing), confirmed: stageShown(call, false), ringing: dialing || (!!call?.joined && waiting) };
}

const FRIENDS_WINDOW = "friends";
const FRIENDS_WINDOW_OPEN_EVENT = "friends-window:open";

export function useAnnounceWhileFriendsHidden() {
  useEffect(() => {
    if (isMobile) return;
    const setFriendsOpen = (open: boolean) => useVoiceStore.getState().setAnnouncing(!open);
    const unlisten = listen<boolean>(FRIENDS_WINDOW_OPEN_EVENT, ({ payload }) => setFriendsOpen(payload));
    void Window.getByLabel(FRIENDS_WINDOW)
      .then((friends) => setFriendsOpen(!!friends))
      .catch(() => setFriendsOpen(false));
    return () => void unlisten.then((off) => off());
  }, []);
}

export function useIsSpeaking(): (uuid: string) => boolean {
  const speaking = useVoiceStore((s) => s.speaking);
  const me = useVoiceStore((s) => s.view.me);
  const muted = useVoiceStore((s) => s.view.muted);
  const peerVoices = useVoiceStore((s) => s.peerVoices);
  return (uuid) => isHeardSpeaking(speaking, me, muted, peerVoices, uuid);
}

export function useIsCallHere(call: CallView | null): boolean {
  return useVoiceStore((s) => !!call && callOnThisDevice(s.view)?.group === call.group);
}

export function useCanWatch(sharer: string): boolean {
  return useVoiceStore((s) => canWatch(callOnThisDevice(s.view), s.view.me, sharer));
}

async function isWindowShown(): Promise<boolean> {
  if (document.hidden) return false;
  if (isMobile) return true;
  return !(await getCurrentWindow().isMinimized().catch(() => false));
}

export function useWindowShown(): boolean {
  const [shown, setShown] = useState(() => !document.hidden);
  useEffect(() => {
    let latest = 0;
    const update = () => {
      const check = ++latest;
      void isWindowShown().then((next) => {
        if (check === latest) setShown(next);
      });
    };
    update();
    document.addEventListener("visibilitychange", update);
    window.addEventListener("resize", update);
    return () => {
      latest = -1;
      document.removeEventListener("visibilitychange", update);
      window.removeEventListener("resize", update);
    };
  }, []);
  return shown;
}

export function useCallTimer(startedAt: number | null | undefined): string | null {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (startedAt == null) return;
    const id = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(id);
  }, [startedAt]);
  return startedAt == null ? null : formatCallDuration(now - startedAt);
}
