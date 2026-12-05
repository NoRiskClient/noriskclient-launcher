import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { useVoiceStore } from "../../store/voice-store";
import { callMode, chatCallTiles } from "../../lib/voice-call";
import { sameUuid } from "../../lib/uuid";
import { PlayerAvatar } from "../friends/window/PlayerAvatar";
import { AnswerButtons, HangUpButton, MuteButtons } from "./CallControls";
import { useCallTimer, useChatCallState, useIsSpeaking, usePlayerName } from "./hooks";
import { usePeerMenu, usePeerVoice } from "./PeerMenu";
import "./voice-call.css";

function StripTile({ uuid, ringing, speaking, self }: { uuid: string; ringing: boolean; speaking: boolean; self: boolean }) {
  const { muted } = usePeerVoice(uuid);
  const { ref, onContextMenu, menu } = usePeerMenu<HTMLSpanElement>(uuid, !self);
  return (
    <span ref={ref} className="vc-tile" data-small data-speaking={speaking && !ringing} onContextMenu={onContextMenu}>
      <PlayerAvatar uuid={uuid} name={usePlayerName(uuid)} size={24} dim={ringing || (!self && muted)} />
      {menu}
    </span>
  );
}

export function CallStrip({ peer }: { peer: string }) {
  const { t } = useTranslation();
  const reduceMotion = useReducedMotion();
  const { call, shown, ringing } = useChatCallState(peer);
  const view = useVoiceStore((s) => s.view);
  const isSpeaking = useIsSpeaking();
  const timer = useCallTimer(shown && call && !ringing ? call.startedAt : null);
  const visible = shown && !!view.me;
  const mode = callMode(call, view.rings);

  return (
    <AnimatePresence initial={false}>
      {visible && (
        <motion.div
          key="call-strip"
          className="vc-strip fw-line-b"
          initial={reduceMotion ? { opacity: 0 } : { opacity: 0, height: 0 }}
          animate={reduceMotion ? { opacity: 1 } : { opacity: 1, height: 44 }}
          exit={reduceMotion ? { opacity: 0 } : { opacity: 0, height: 0 }}
          transition={{ duration: 0.18, ease: "easeOut" }}
        >
          <Icon icon="solar:phone-calling-bold" className="h-4 w-4 shrink-0 text-[var(--fw-success)]" />
          <span className="flex gap-1">
            {chatCallTiles(call, view.me, peer)
              .slice(0, 5)
              .map((tile) => (
                <StripTile key={tile.uuid} uuid={tile.uuid} ringing={tile.ringing} speaking={isSpeaking(tile.uuid)} self={sameUuid(tile.uuid, view.me)} />
              ))}
          </span>
          <span className="fw-label fw-num min-w-0 flex-1 truncate">{ringing ? t("voice.calling") : timer}</span>
          {mode === "joined" ? (
            <>
              <MuteButtons withDevices={false} />
              <HangUpButton wide={false} />
            </>
          ) : (
            call && <AnswerButtons group={call.group} incoming={mode === "incoming"} wide={false} />
          )}
        </motion.div>
      )}
    </AnimatePresence>
  );
}
