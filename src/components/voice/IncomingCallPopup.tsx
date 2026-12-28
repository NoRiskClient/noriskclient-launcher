import { createPortal } from "react-dom";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { useVoiceStore } from "../../store/voice-store";
import { isLinked, type RingView } from "../../lib/voice-call";
import { PlayerAvatar } from "../friends/window/PlayerAvatar";
import { usePlayerName } from "./hooks";
import "../friends/window/friends-window.css";
import "./voice-call.css";

function RingCard({ ring }: { ring: RingView }) {
  const { t } = useTranslation();
  const view = useVoiceStore((s) => s.view);
  const { join, decline } = useVoiceStore.getState();
  const knownName = usePlayerName(ring.from);
  const name = ring.fromName ?? knownName;
  const call = view.calls.find((c) => c.group === ring.group);
  const others = call ? call.members.length - 1 : 0;
  const busy = isLinked(view);
  const acceptLabel = busy ? t("voice.switch_call") : t("voice.accept");

  return (
    <div className="vc-popup-card flex flex-col items-center gap-3 px-5 pb-5 pt-6">
      <span className="vc-tile" data-ringing="true">
        <PlayerAvatar uuid={ring.from} name={name} size={72} />
      </span>
      <div className="min-w-0 text-center">
        <p className="fw-name-lg fw-ink truncate">{name}</p>
        <p className="fw-meta fw-muted">{others > 0 ? t("voice.incoming_group", { count: others }) : t("voice.incoming")}</p>
        {busy && <p className="fw-meta fw-faint mt-1">{t("voice.incoming_busy")}</p>}
      </div>
      <div className="mt-1 flex w-full flex-wrap gap-2">
        <button type="button" className="fw-btn fw-btn-danger flex-1" onClick={() => void decline(ring.group)}>
          <Icon icon="solar:end-call-bold" className="h-4 w-4" />
          {t("voice.decline")}
        </button>
        <button type="button" className="fw-btn fw-btn-ghost flex-1" onClick={() => void join(ring.group)} autoFocus>
          <Icon icon={busy ? "solar:transfer-horizontal-bold" : "solar:phone-calling-bold"} className="h-4 w-4" />
          {acceptLabel}
        </button>
      </div>
    </div>
  );
}

export function IncomingCallPopup() {
  const { t } = useTranslation();
  const ring = useVoiceStore((s) => (s.announcing ? (s.view.rings[0] ?? null) : null));
  const reduceMotion = useReducedMotion();

  return createPortal(
    <AnimatePresence>
      {ring && (
        <motion.div
          key={ring.group}
          className="fw-portal vc-popup"
          role="alertdialog"
          aria-label={t("voice.incoming")}
          initial={reduceMotion ? { opacity: 0 } : { opacity: 0, y: 24, scale: 0.96 }}
          animate={{ opacity: 1, y: 0, scale: 1 }}
          exit={reduceMotion ? { opacity: 0 } : { opacity: 0, y: 16, scale: 0.96 }}
          transition={{ duration: 0.2, ease: "easeOut" }}
        >
          <RingCard ring={ring} />
        </motion.div>
      )}
    </AnimatePresence>,
    document.body,
  );
}
