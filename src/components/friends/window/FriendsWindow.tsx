import { useEffect, useRef } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useFriendsStore } from "../../../store/friends-store";
import { useChatStore } from "../../../store/chat-store";
import { useThemeStore } from "../../../store/useThemeStore";
import { useFontStore } from "../../../store/font-store";
import { useMinecraftAuthStore } from "../../../store/minecraft-auth-store";
import { FriendsTitlebar } from "./FriendsTitlebar";
import { ChatView } from "./chat/ChatView";
import { ConnectionLine } from "./ConnectionLine";
import { FriendsUnavailable } from "./FriendsUnavailable";
import { FriendsPanel, useFriendsRefresh, useFriendsUnavailableReason } from "./FriendsPanel";
import { useRailFits } from "./rail/useRailFits";
import { useLauncherAdsStore } from "../../../store/launcher-ads-store";
import { BackgroundEffect } from "../../effects/BackgroundEffect";
import { useBackgroundEffectStore } from "../../../store/background-effect-store";
import { useQualitySettingsStore } from "../../../store/quality-settings-store";
import { POPOUT_CHAT_UUID } from "./popout";
import { followFriends } from "../../../lib/friend-events";
import { IncomingCallPopup } from "../../voice/IncomingCallPopup";
import { VoiceSounds } from "../../voice/VoiceSounds";
import { useShareStore } from "../../../store/share-store";
import { useVoiceStore } from "../../../store/voice-store";
import "./friends-window.css";

const SYNCED_STORES = [useThemeStore, useBackgroundEffectStore, useQualitySettingsStore];

export function FriendsWindow() {
  const hasLoadedFriends = useFriendsStore((s) => s.hasLoadedFriends);
  const searchRef = useRef<HTMLInputElement>(null);
  const railFits = useRailFits();
  const popoutFriend = useFriendsStore((s) =>
    POPOUT_CHAT_UUID ? s.friends.find((f) => f.uuid.toLowerCase() === POPOUT_CHAT_UUID.toLowerCase()) ?? null : null,
  );
  const { refreshAll, refreshing } = useFriendsRefresh({ friendsOnly: !!POPOUT_CHAT_UUID });
  const unavailableReason = useFriendsUnavailableReason(refreshing);

  useEffect(() => {
    const theme = useThemeStore.getState();
    theme.applyAccentColorToDOM();
    theme.applyBorderRadiusToDOM();
    useFontStore.getState().applyFontToDOM();
    void useMinecraftAuthStore.getState().initializeAccounts();
    void useLauncherAdsStore.getState().refresh();

    const onStorage = (e: StorageEvent) => {
      const store = SYNCED_STORES.find((s) => s.persist.getOptions().name === e.key);
      if (store) void store.persist.rehydrate();
    };
    window.addEventListener("storage", onStorage);
    return () => window.removeEventListener("storage", onStorage);
  }, []);

  useEffect(() => useVoiceStore.getState().init({ announcing: !POPOUT_CHAT_UUID }), []);
  useEffect(() => useShareStore.getState().init(), []);
  useEffect(followFriends, []);

  useEffect(() => {
    if (POPOUT_CHAT_UUID) return;
    const unlisten = listen("chat:message_received", () => void useChatStore.getState().loadChats());
    return () => {
      void unlisten.then((fn) => fn());
    };
  }, []);

  useEffect(() => {
    const unlisten = getCurrentWindow().onFocusChanged(({ payload: focused }) => {
      if (focused) void refreshAll({ force: false });
    });
    return () => {
      void unlisten.then((fn) => fn());
    };
  }, [refreshAll]);

  useEffect(() => {
    if (POPOUT_CHAT_UUID && hasLoadedFriends && !popoutFriend) void getCurrentWindow().close();
  }, [hasLoadedFriends, popoutFriend]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "f") {
        e.preventDefault();
        searchRef.current?.focus();
        searchRef.current?.select();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  return (
    <div className="fw-root relative flex h-screen flex-col overflow-hidden">
      {!POPOUT_CHAT_UUID && (
        <div className="pointer-events-none absolute inset-0">
          <BackgroundEffect />
        </div>
      )}
      {!POPOUT_CHAT_UUID && (
        <>
          <IncomingCallPopup />
          <VoiceSounds />
        </>
      )}
      <FriendsTitlebar onRefresh={() => void refreshAll({ manual: true })} refreshing={refreshing} />
      {!unavailableReason && <ConnectionLine />}

      {POPOUT_CHAT_UUID && unavailableReason ? (
        <FriendsUnavailable message={unavailableReason} onRetry={() => void refreshAll({ manual: true })} />
      ) : POPOUT_CHAT_UUID ? (
        <div className="relative z-10 flex min-h-0 flex-1">
          {popoutFriend && <ChatView key={popoutFriend.uuid} friend={popoutFriend} />}
        </div>
      ) : (
        <FriendsPanel
          ref={searchRef}
          refreshing={refreshing}
          onRetry={() => void refreshAll({ manual: true })}
          showRail={railFits}
        />
      )}
    </div>
  );
}
