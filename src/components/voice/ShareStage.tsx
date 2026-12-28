import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { useShareStore } from "../../store/share-store";
import { useVoiceStore } from "../../store/voice-store";
import { callShares, shareOf } from "../../lib/share";
import { sameUuid } from "../../lib/uuid";
import type { CallView } from "../../lib/voice-call";
import { PlayerAvatar } from "../friends/window/PlayerAvatar";
import { QualityMenu } from "./QualityMenu";
import { ShareTile } from "./ShareTile";
import { ShareViewers } from "./ShareViewers";
import { useChatCallState, useIsCallHere, usePlayerName, useWindowShown } from "./hooks";
import "./share.css";

function OwnShareRow({ viewers }: { viewers: string[] }) {
  const { t } = useTranslation();
  const { phase, source, quality } = useShareStore((s) => s.own);
  const setQuality = useShareStore((s) => s.setQuality);
  const stop = useShareStore((s) => s.stop);
  const title = source?.kind === "screen" ? t("voice.share.your_screen") : source?.title;
  return (
    <div className="vs-row">
      <Icon icon="mdi:monitor-share" className="h-4 w-4 shrink-0 text-[var(--fw-count)]" />
      <p className="fw-name min-w-0 flex-1 truncate">
        {phase === "starting" ? t("voice.share.starting") : t("voice.share.you_share")}
        {title && <span className="fw-muted"> · {title}</span>}
      </p>
      <ShareViewers viewers={viewers} />
      <QualityMenu quality={quality} onPick={setQuality} />
      <button type="button" className="vs-text-btn vs-stop fw-meta" onClick={stop} aria-label={t("voice.share.stop")}>
        {t("voice.share.stop_short")}
      </button>
    </div>
  );
}

function WatchRow({ sharers }: { sharers: string[] }) {
  const { t } = useTranslation();
  const name = usePlayerName(sharers[0]);
  const watch = useShareStore((s) => s.watch);
  const others = sharers.length - 1;
  return (
    <div className="vs-row">
      <span className="flex shrink-0 gap-1">
        {sharers.map((sharer) => (
          <PlayerAvatar key={sharer} uuid={sharer} size={20} />
        ))}
      </span>
      <p className="fw-name min-w-0 flex-1 truncate">{others > 0 ? t("voice.share.are_live", { name, count: others }) : t("voice.share.is_live", { name })}</p>
      <button
        type="button"
        className="vs-text-btn vs-watch fw-meta"
        onClick={() => watch(...sharers)}
        aria-label={others > 0 ? undefined : t("voice.share.watch_name", { name })}
      >
        {others > 0 ? t("voice.share.watch_all") : t("voice.share.watch")}
      </button>
    </div>
  );
}

function ShareTiles({ call, watching }: { call: CallView; watching: string[] }) {
  const focused = useShareStore((s) => s.focused);
  const shown = useWindowShown();
  const alone = watching.length === 1;
  return (
    <div className="vs-tiles" data-grid={!alone && !focused}>
      {watching.map((sharer) => (
        <ShareTile key={sharer} sharer={sharer} share={shareOf(call, sharer)} large={alone || sameUuid(sharer, focused)} alone={alone} shown={shown} />
      ))}
    </div>
  );
}

export function ShareStage({ peer }: { peer: string }) {
  const { t } = useTranslation();
  const { call } = useChatCallState(peer);
  const isCallHere = useIsCallHere(call);
  const me = useVoiceStore((s) => s.view.me);
  const sharing = useShareStore((s) => s.own.phase !== "idle");
  const watching = useShareStore((s) => s.watching);
  if (!call || !isCallHere) return null;

  const isWatched = (uuid: string) => watching.some((sharer) => sameUuid(sharer, uuid));
  const offered = callShares(call)
    .map((share) => share.sharer)
    .filter((sharer) => !sameUuid(sharer, me) && !isWatched(sharer));
  if (!sharing && offered.length === 0 && watching.length === 0) return null;

  return (
    <section className="vs-stage" aria-label={t("voice.share.streams")}>
      {sharing && <OwnShareRow viewers={shareOf(call, me)?.viewers ?? []} />}
      {offered.length > 0 && <WatchRow sharers={offered} />}
      {watching.length > 0 && <ShareTiles call={call} watching={watching} />}
    </section>
  );
}
