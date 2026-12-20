import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { useVoiceStore } from "../../store/voice-store";
import { useShareStore } from "../../store/share-store";
import { useFriendsStore } from "../../store/friends-store";
import { currentCall, isLinked, movedKey, type VoiceView } from "../../lib/voice-call";
import { sameUuid } from "../../lib/uuid";
import { Tooltip } from "../ui/Tooltip";
import { usePlayerName } from "./hooks";
import "./voice-call.css";
import "./share.css";

type Tone = "ok" | "wait" | "bad";

function connection(view: VoiceView, named: boolean): { key: string; tone: Tone } {
  if (view.phase === "moved") return { key: movedKey(view.movedTo), tone: "wait" };
  if (view.phase === "dialing" || view.waiting) return { key: named ? "voice.calling_name" : "voice.calling", tone: "wait" };
  if (view.phase === "joining") return { key: "voice.connecting", tone: "wait" };
  return view.audioConnected ? { key: "voice.connected", tone: "ok" } : { key: "voice.reconnecting", tone: "bad" };
}

export function VoicePanel() {
  const { t } = useTranslation();
  const reduceMotion = useReducedMotion();
  const view = useVoiceStore((s) => s.view);
  const { hangUp, takeOver } = useVoiceStore.getState();
  const friends = useFriendsStore((s) => s.friends);
  const openChat = useFriendsStore((s) => s.openChat);
  const sharing = useShareStore((s) => s.own.phase !== "idle");
  const stopSharing = useShareStore((s) => s.stop);
  const call = currentCall(view);
  const others = call ? [...call.members.map((m) => m.uuid), ...call.ringing.map((r) => r.uuid)].filter((u) => !sameUuid(u, view.me)) : [];
  const dialingPeer = useVoiceStore((s) => s.dialingPeer);
  const firstName = usePlayerName(others[0] ?? dialingPeer);
  const peer = friends.find((f) => sameUuid(f.uuid, others[0] ?? dialingPeer));
  const state = connection(view, !!firstName);
  const cancelling = view.waiting || view.phase === "dialing";
  const title = others.length > 1 ? t("voice.call_with_many", { name: firstName, count: others.length - 1 }) : firstName || t("voice.call_title");

  return (
    <AnimatePresence initial={false}>
      {isLinked(view) && (
        <motion.div
          key="voice-panel"
          className="fw-line-t overflow-hidden"
          initial={reduceMotion ? { opacity: 0 } : { opacity: 0, height: 0 }}
          animate={reduceMotion ? { opacity: 1 } : { opacity: 1, height: "auto" }}
          exit={reduceMotion ? { opacity: 0 } : { opacity: 0, height: 0 }}
          transition={{ duration: 0.18, ease: "easeOut" }}
        >
          <div className="flex items-center gap-2 px-4 py-2">
            <div className="min-w-0 flex-1">
              <p className="vc-signal fw-name flex items-center gap-1 truncate" data-tone={state.tone}>
                <Icon icon={state.tone === "ok" ? "mdi:signal-cellular-3" : "mdi:signal-cellular-1"} className="h-4 w-4 shrink-0" />
                <span className="truncate">{t(state.key, { name: firstName })}</span>
              </p>
              <button
                type="button"
                className="fw-meta fw-faint block max-w-full truncate bg-transparent text-left hover:text-[var(--fw-ink)] hover:underline disabled:no-underline"
                onClick={() => peer && openChat(peer)}
                disabled={!peer}
              >
                {title}
              </button>
              {view.audioConnected && !view.microphone && (
                <p className="fw-meta block truncate text-[var(--fw-danger)]">{t("voice.no_microphone")}</p>
              )}
            </div>
            {view.phase === "moved" && (
              <Tooltip content={t("voice.take_over")} position="top">
                <button type="button" className="fw-icon-btn vc-panel-btn" onClick={() => void takeOver()} aria-label={t("voice.take_over")}>
                  <Icon icon="solar:transfer-horizontal-bold" className="h-4 w-4" />
                </button>
              </Tooltip>
            )}
            {sharing && (
              <Tooltip content={t("voice.share.stop")} position="top">
                <button type="button" className="fw-icon-btn vc-panel-btn" data-on onClick={stopSharing} aria-label={t("voice.share.stop")}>
                  <Icon icon="mdi:monitor-share" className="h-4 w-4" />
                </button>
              </Tooltip>
            )}
            <Tooltip content={cancelling ? t("voice.cancel") : t("voice.disconnect")} position="top">
              <button
                type="button"
                className="fw-icon-btn vc-panel-btn vc-hangup"
                onClick={() => void hangUp()}
                aria-label={cancelling ? t("voice.cancel") : t("voice.disconnect")}
              >
                <Icon icon="solar:end-call-bold" className="h-4 w-4" />
              </button>
            </Tooltip>
          </div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}

export function VoiceSelfButtons() {
  const { t } = useTranslation();
  const view = useVoiceStore((s) => s.view);
  const speakingMe = useVoiceStore((s) => s.speaking.me);
  const { toggleMute, toggleDeafen } = useVoiceStore.getState();
  if (!isLinked(view)) return null;
  return (
    <>
      <Tooltip content={view.muted ? t("voice.unmute") : t("voice.mute")} position="top">
        <button
          type="button"
          className="fw-icon-btn"
          data-off={view.muted}
          data-speaking={speakingMe && !view.muted}
          onClick={() => void toggleMute()}
          aria-label={view.muted ? t("voice.unmute") : t("voice.mute")}
          aria-pressed={view.muted}
        >
          <Icon icon={view.muted ? "mdi:microphone-off" : "solar:microphone-bold"} className="h-4 w-4" />
        </button>
      </Tooltip>
      <Tooltip content={view.deafened ? t("voice.undeafen") : t("voice.deafen")} position="top">
        <button
          type="button"
          className="fw-icon-btn"
          data-off={view.deafened}
          onClick={() => void toggleDeafen()}
          aria-label={view.deafened ? t("voice.undeafen") : t("voice.deafen")}
          aria-pressed={view.deafened}
        >
          <Icon icon={view.deafened ? "mdi:headphones-off" : "solar:headphones-round-bold"} className="h-4 w-4" />
        </button>
      </Tooltip>
    </>
  );
}
