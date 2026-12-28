import { create } from "zustand";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { i18n } from "../i18n";
import { toast } from "../components/ui/GlobalToaster";
import { isMobile } from "../lib/platform";
import { NOT_SHARING, shareFailureKey, shareOf, type OwnShare, type ShareAvailability, type ShareQuality, type ShareSource } from "../lib/share";
import { callOnThisDevice, type VoiceView } from "../lib/voice-call";
import { sameUuid } from "../lib/uuid";
import { useVoiceStore } from "./voice-store";

export const ENDED_SHOWN_MS = 3_000;

interface ShareState {
  own: OwnShare;
  availability: ShareAvailability | null;
  watching: string[];
  focused: string | null;
  init: () => () => void;
  loadAvailability: () => void;
  start: (source: ShareSource, quality: ShareQuality) => Promise<string | null>;
  setQuality: (quality: ShareQuality) => void;
  stop: () => void;
  watch: (...sharers: string[]) => void;
  unwatch: (sharer: string) => void;
  focus: (sharer: string | null) => void;
}

function report(error: unknown) {
  toast.error(i18n.t(shareFailureKey(error)));
}

export const useShareStore = create<ShareState>((set, get) => {
  let isStarting = false;

  const applyOwn = (own: OwnShare) => {
    const wasSharing = get().own.phase !== "idle";
    set({ own });
    if (own.failure && wasSharing && !isStarting && useVoiceStore.getState().announcing) report(own.failure);
  };

  const followCall = (view: VoiceView, prev: VoiceView) => {
    const call = callOnThisDevice(view);
    if (call?.group !== callOnThisDevice(prev)?.group) return set({ watching: [], focused: null });
    for (const sharer of get().watching) {
      if (shareOf(call, sharer) || !shareOf(callOnThisDevice(prev), sharer)) continue;
      setTimeout(() => {
        if (!shareOf(callOnThisDevice(useVoiceStore.getState().view), sharer)) get().unwatch(sharer);
      }, ENDED_SHOWN_MS);
    }
  };

  return {
    own: NOT_SHARING,
    availability: null,
    watching: [],
    focused: null,
    init: () => {
      const offVoice = useVoiceStore.subscribe((state, prev) => {
        if (state.view !== prev.view) followCall(state.view, prev.view);
      });
      if (isMobile) return offVoice;
      let eventSeen = false;
      const offOwn = listen<OwnShare>("voice:share", ({ payload }) => {
        eventSeen = true;
        applyOwn(payload);
      });
      void invoke<OwnShare>("share_own")
        .then((own) => {
          if (!eventSeen) set({ own });
        })
        .catch(() => {});
      return () => {
        offVoice();
        void offOwn.then((off) => off());
      };
    },
    loadAvailability: () => {
      void invoke<ShareAvailability>("share_availability")
        .then((availability) => set({ availability }))
        .catch(() => {});
    },
    start: async (source, quality) => {
      isStarting = true;
      try {
        await invoke("share_start", { source: source.id, quality });
        return null;
      } catch (e) {
        return shareFailureKey(e);
      } finally {
        isStarting = false;
      }
    },
    setQuality: (quality) => void invoke("share_set_quality", { quality }).catch(report),
    stop: () => void invoke("share_stop").catch(report),
    watch: (...sharers) =>
      set((s) => ({
        watching: [...s.watching, ...sharers.filter((sharer) => !s.watching.some((uuid) => sameUuid(uuid, sharer)))],
        focused: sharers.length === 1 ? sharers[0] : null,
      })),
    unwatch: (sharer) =>
      set((s) => {
        const watching = s.watching.filter((uuid) => !sameUuid(uuid, sharer));
        return { watching, focused: sameUuid(s.focused, sharer) ? (watching[0] ?? null) : s.focused };
      }),
    focus: (focused) => set({ focused }),
  };
});
