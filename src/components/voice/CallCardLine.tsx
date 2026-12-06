import { useEffect } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { useVoiceStore } from "../../store/voice-store";
import { useFriendsStore } from "../../store/friends-store";
import { callCardSummary, type CallCard } from "../../lib/voice-call";
import { formatClock } from "../friends/window/time";
import { usePlayerName } from "./hooks";
import "./voice-call.css";

const MINUTE = 60_000;

function lastedKey(ms: number): [string, number] {
  const minutes = Math.max(1, Math.round(ms / MINUTE));
  return minutes >= 60 ? ["voice.card.lasted_hours", Math.round(minutes / 60)] : ["voice.card.lasted_minutes", minutes];
}

export function CallCardLine({ card, chatId, caller, ts }: { card: CallCard; chatId: string; caller: string; ts: number }) {
  const { t } = useTranslation();
  const me = useFriendsStore((s) => s.currentUser?.uuid ?? "");
  const name = usePlayerName(caller);
  const view = useVoiceStore((s) => s.view);
  const join = useVoiceStore((s) => s.join);
  const rememberChatCall = useVoiceStore((s) => s.rememberChatCall);
  const { state, durationMs } = callCardSummary(card, me);
  const running = state === "running";

  useEffect(() => {
    if (running) rememberChatCall(chatId, card.callId);
  }, [running, chatId, card.callId, rememberChatCall]);

  const live = view.calls.find((c) => c.group === card.callId);
  const canJoin = running && !!live && !live.joined && live.members.length > 0;
  const lasted = durationMs != null ? lastedKey(durationMs) : null;

  return (
    <div className="vc-call-line" role="note">
      <span className="vc-call-line-icon" data-missed={state === "missed"}>
        <Icon icon={state === "missed" ? "solar:phone-calling-rounded-bold" : "solar:phone-bold"} className="h-3.5 w-3.5" />
      </span>
      <p className="fw-meta fw-muted min-w-0 flex-1">
        {state === "missed" ? (
          <span className="text-[var(--fw-danger)]">{t("voice.card.missed", { name })}</span>
        ) : (
          <span>
            <span className="fw-ink">{name}</span> {t("voice.card.started")}
          </span>
        )}
        {lasted && <span>{t(lasted[0], { count: lasted[1] })}</span>}
        <span className="fw-faint fw-num">{` · ${formatClock(ts)}`}</span>
      </p>
      {canJoin && (
        <button type="button" className="fw-btn fw-btn-ghost" onClick={() => void join(card.callId)}>
          {t("voice.join")}
        </button>
      )}
    </div>
  );
}
