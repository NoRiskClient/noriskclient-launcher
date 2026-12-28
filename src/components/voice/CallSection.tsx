import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { useVoiceStore } from "../../store/voice-store";
import { callMode, chatCallTiles, type CallTile } from "../../lib/voice-call";
import { sameUuid } from "../../lib/uuid";
import { PlayerAvatar } from "../friends/window/PlayerAvatar";
import { AnswerButtons, HangUpButton, InviteButton, MuteButtons, TakeOverButton } from "./CallControls";
import { LiveBadge } from "./LiveBadge";
import { ShareButton } from "./ShareButton";
import { useCallTimer, useChatCallState, useIsSpeaking, usePlayerName } from "./hooks";
import { usePeerMenu, usePeerVoice } from "./PeerMenu";
import "./voice-call.css";

function CallRow({ tile, speaking, self }: { tile: CallTile; speaking: boolean; self: boolean }) {
  const { t } = useTranslation();
  const name = usePlayerName(tile.uuid);
  const { muted: mutedForMe } = usePeerVoice(tile.uuid);
  const { ref, onContextMenu, menu } = usePeerMenu<HTMLLIElement>(tile.uuid, !self);
  return (
    <li ref={ref} className="vc-row" data-ringing={tile.ringing} onContextMenu={onContextMenu}>
      <span className="vc-tile" data-small data-speaking={speaking && !tile.ringing}>
        <PlayerAvatar uuid={tile.uuid} name={name} size={32} dim={tile.ringing} />
      </span>
      <span className="min-w-0 flex-1 leading-tight">
        <span className="fw-name fw-ink block truncate">{name}</span>
        {tile.ringing && <span className="fw-meta fw-faint block">{t("voice.calling")}</span>}
      </span>
      <LiveBadge sharer={tile.uuid} />
      {tile.muted && !tile.deafened && <Icon icon="mdi:microphone-off" className="h-4 w-4 shrink-0 text-[var(--fw-danger)]" aria-label={t("voice.mute")} />}
      {tile.deafened && <Icon icon="mdi:headphones-off" className="h-4 w-4 shrink-0 text-[var(--fw-danger)]" aria-label={t("voice.deafen")} />}
      {!self && mutedForMe && <Icon icon="solar:volume-cross-bold" className="h-4 w-4 shrink-0 text-[var(--fw-danger)]" aria-label={t("voice.peer.muted_for_me")} />}
      {menu}
    </li>
  );
}

export function CallSection({ peer }: { peer: string }) {
  const { t } = useTranslation();
  const { call, confirmed, ringing } = useChatCallState(peer);
  const view = useVoiceStore((s) => s.view);
  const isSpeaking = useIsSpeaking();
  const timer = useCallTimer(confirmed && call && !ringing ? call.startedAt : null);
  if (!confirmed || !view.me) return null;
  const mode = callMode(call, view.rings);
  const tiles = chatCallTiles(call, view.me, peer);

  return (
    <section className="vc-section">
      <p className="fw-label fw-num flex items-center gap-1.5">
        <Icon icon="solar:phone-calling-bold" className="h-3.5 w-3.5 text-[var(--fw-success)]" />
        {t("voice.section_title")}
        {timer && <span>· {timer}</span>}
      </p>
      <ul className="vc-rows">
        {tiles.map((tile) => (
          <CallRow key={tile.uuid} tile={tile} speaking={isSpeaking(tile.uuid)} self={sameUuid(tile.uuid, view.me)} />
        ))}
      </ul>
      <div className="vc-actions">
        {mode === "joined" ? (
          <>
            <div className="vc-control-row">
              <MuteButtons withDevices />
              {call && <ShareButton call={call} />}
              {call && <InviteButton call={call} />}
            </div>
            <TakeOverButton />
            <HangUpButton wide />
          </>
        ) : (
          call && (
            <div className="vc-answer-row">
              <AnswerButtons group={call.group} incoming={mode === "incoming"} wide />
            </div>
          )
        )}
      </div>
    </section>
  );
}
