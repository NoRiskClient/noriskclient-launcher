import { create } from "zustand";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { i18n } from "../i18n";
import { toast } from "../components/ui/GlobalToaster";
import { isMobile } from "../lib/platform";
import { callEndMessageKey, commandErrorKey, IDLE_VOICE, withPeerVoice, type AudioDevices, type ChatCalls, type PeerVoice, type PeerVoices, type Speaking, type VoiceView } from "../lib/voice-call";
import { sameUuid } from "../lib/uuid";
import { useFriendsStore } from "./friends-store";

interface VoiceState {
  view: VoiceView;
  speaking: Speaking;
  chatCalls: ChatCalls;
  dialingChat: string | null;
  dialingPeer: string | null;
  announcing: boolean;
  init: (options: { announcing: boolean }) => () => void;
  setAnnouncing: (announcing: boolean) => void;
  callChat: (chatId: string, peer: string) => Promise<void>;
  callFriend: (friendUuid: string) => Promise<void>;
  join: (group: string) => Promise<void>;
  decline: (group: string) => Promise<void>;
  invite: (players: string[]) => Promise<void>;
  hangUp: () => Promise<void>;
  takeOver: () => Promise<void>;
  toggleMute: () => Promise<void>;
  toggleDeafen: () => Promise<void>;
  rememberChatCall: (chatId: string, group: string) => void;
  devices: AudioDevices | null;
  loadDevices: () => void;
  pickDevice: (kind: "input" | "output", id: string | null) => void;
  online: boolean;
  soundVolume: number;
  setSoundVolume: (volume: number) => void;
  peerVoices: PeerVoices;
  setPeerVoice: (player: string, peer: PeerVoice, save: boolean) => void;
}

let devicePicks = 0;

const NOT_SPEAKING: Speaking = { me: false, peers: [] };
const QUIET_ENDS = ["ended"];

async function run(command: string, args?: Record<string, unknown>): Promise<boolean> {
  try {
    await invoke(command, args);
    return true;
  } catch (e) {
    toast.error(i18n.t(commandErrorKey(e)));
    return false;
  }
}

export async function saveVoiceSetting(command: string, args: Record<string, unknown>): Promise<void> {
  try {
    await invoke(command, args);
  } catch {
    toast.error(i18n.t("voice.settings.save_failed"));
  }
}

function friendName(uuid: string): string | undefined {
  return useFriendsStore.getState().friends.find((friend) => sameUuid(friend.uuid, uuid))?.username;
}

export const useVoiceStore = create<VoiceState>((set, get) => {
  const applyView = (view: VoiceView) =>
    set((s) => {
      const dialing = s.dialingChat;
      const linked = dialing && view.group && view.phase === "inCall";
      return {
        view,
        speaking: view.phase === "idle" ? NOT_SPEAKING : s.speaking,
        chatCalls: linked ? { ...s.chatCalls, [dialing]: view.group! } : s.chatCalls,
        dialingChat: view.phase === "dialing" ? dialing : null,
        dialingPeer: view.phase === "idle" ? null : s.dialingPeer,
      };
    });

  return {
    view: IDLE_VOICE,
    speaking: NOT_SPEAKING,
    chatCalls: {},
    dialingChat: null,
    dialingPeer: null,
    announcing: false,
    devices: null,
    loadDevices: () => {
      const picksBefore = devicePicks;
      void invoke<AudioDevices>("voice_devices")
        .then((devices) => {
          if (devicePicks === picksBefore) set({ devices });
        })
        .catch(() => {});
    },
    pickDevice: (kind, id) => {
      const devices = get().devices;
      if (!devices) return;
      const next = { ...devices, [kind]: id };
      devicePicks += 1;
      set({ devices: next });
      void saveVoiceSetting("voice_set_devices", { input: next.input, output: next.output });
    },
    online: true,
    soundVolume: 100,
    setSoundVolume: (soundVolume) => set({ soundVolume }),
    peerVoices: {},
    setPeerVoice: (player, peer, save) => {
      set((s) => ({ peerVoices: withPeerVoice(s.peerVoices, player, peer) }));
      if (save) void saveVoiceSetting("voice_set_peer", { player, peer });
    },
    setAnnouncing: (announcing) => set({ announcing }),
    init: ({ announcing }) => {
      set({ announcing });
      if (isMobile) return () => {};
      void invoke<VoiceView>("voice_state").then(applyView).catch(() => {});
      let liveEventSeen = false;
      void invoke<boolean>("is_live_connected")
        .then((online) => {
          if (!liveEventSeen) set({ online });
        })
        .catch(() => {});
      get().loadDevices();
      void invoke<{ sound_volume: number }>("voice_tuning")
        .then(({ sound_volume }) => set({ soundVolume: sound_volume }))
        .catch(() => {});
      void invoke<PeerVoices>("voice_peers")
        .then((peerVoices) => set({ peerVoices }))
        .catch(() => {});
      const unlisteners = [
        listen("live:connected", () => {
          liveEventSeen = true;
          set({ online: true });
        }),
        listen("live:disconnected", () => {
          liveEventSeen = true;
          set({ online: false });
        }),
        listen<VoiceView>("voice:state", ({ payload }) => applyView(payload)),
        listen<Speaking>("voice:speaking", ({ payload }) => set({ speaking: payload })),
        listen<{ reason: string }>("voice:ended", ({ payload }) => {
          const key = callEndMessageKey(payload.reason);
          if (!key || !get().announcing) return;
          if (QUIET_ENDS.includes(payload.reason)) toast.info(i18n.t(key));
          else toast.error(i18n.t(key));
        }),
        listen<{ from: string; name: string | null }>("voice:missed", ({ payload }) => {
          if (get().announcing) toast.info(i18n.t("voice.card.missed", { name: friendName(payload.from) ?? payload.name ?? "?" }));
        }),
        listen<{ players: string[] }>("voice:no_answer", ({ payload }) => {
          if (!get().announcing) return;
          payload.players.map(friendName).forEach((name) => toast.info(name ? i18n.t("voice.no_answer", { name }) : i18n.t("voice.end.timeout")));
        }),
        listen<string>("voice:audio_error", () => {
          if (get().announcing) toast.error(i18n.t("voice.audio_error"));
        }),
      ];
      return () => unlisteners.forEach((p) => void p.then((off) => off()));
    },
    callChat: async (chatId, peer) => {
      set({ dialingChat: chatId, dialingPeer: peer });
      await run("voice_call_chat", { chatId });
    },
    callFriend: async (friendUuid) => {
      if (sameUuid(friendUuid, get().view.me)) return;
      set({ dialingPeer: friendUuid });
      await run("voice_call", { players: [friendUuid] });
    },
    join: async (group) => void (await run("voice_join", { group })),
    decline: async (group) => void (await run("voice_decline", { group })),
    invite: async (players) => void (await run("voice_invite", { players })),
    hangUp: async () => void (await run("voice_hang_up")),
    takeOver: async () => void (await run("voice_take_over")),
    toggleMute: async () => {
      const { muted, deafened } = get().view;
      if (deafened) {
        if (await run("voice_set_deafened", { deafened: false })) await run("voice_set_muted", { muted: false });
        return;
      }
      await run("voice_set_muted", { muted: !muted });
    },
    toggleDeafen: async () => void (await run("voice_set_deafened", { deafened: !get().view.deafened })),
    rememberChatCall: (chatId, group) =>
      set((s) => (s.chatCalls[chatId] === group ? s : { chatCalls: { ...s.chatCalls, [chatId]: group } })),
  };
});
