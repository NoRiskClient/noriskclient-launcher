import { useEffect, useRef, useState } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { ENDED_SHOWN_MS, useShareStore } from "../../store/share-store";
import type { ShareView } from "../../lib/share";
import type { StreamPhase } from "../../lib/share-stream";
import { ShareViewers } from "./ShareViewers";
import { usePlayerName } from "./hooks";
import { useShareStream } from "./useShareStream";

const STATUS_KEY: Record<Exclude<StreamPhase, "live">, string> = {
  connecting: "voice.share.connecting",
  lost: "voice.share.lost",
  failed: "voice.share.failed",
  unsupported: "voice.share.unsupported",
  ended: "voice.share.ended",
};

type PhoneVideo = HTMLVideoElement & { webkitEnterFullscreen?: () => void };

function useFullscreen() {
  const ref = useRef<HTMLDivElement>(null);
  const videoRef = useRef<HTMLVideoElement>(null);
  const [isFullscreen, setIsFullscreen] = useState(false);

  useEffect(() => {
    const update = () => setIsFullscreen(!!ref.current && document.fullscreenElement === ref.current);
    document.addEventListener("fullscreenchange", update);
    return () => document.removeEventListener("fullscreenchange", update);
  }, []);

  const toggle = () => {
    if (document.fullscreenElement) return void document.exitFullscreen();
    if (ref.current?.requestFullscreen) return void ref.current.requestFullscreen().catch(() => {});
    (videoRef.current as PhoneVideo | null)?.webkitEnterFullscreen?.();
  };
  return { ref, videoRef, isFullscreen, toggle };
}

interface ShareTileProps {
  sharer: string;
  share: ShareView | undefined;
  large: boolean;
  alone: boolean;
  shown: boolean;
}

export function ShareTile({ sharer, share, large, alone, shown }: ShareTileProps) {
  const { t } = useTranslation();
  const name = usePlayerName(sharer);
  const { unwatch, focus } = useShareStore.getState();
  const { ref, videoRef, isFullscreen, toggle } = useFullscreen();
  const { phase, retry } = useShareStream(sharer, large || isFullscreen ? "high" : "low", shown && !!share, videoRef);

  useEffect(() => {
    if (phase !== "ended") return;
    const timer = setTimeout(() => unwatch(sharer), ENDED_SHOWN_MS);
    return () => clearTimeout(timer);
  }, [phase, sharer, unwatch]);

  const status = share ? phase : "ended";
  const fullscreenLabel = isFullscreen ? t("voice.share.fullscreen_exit") : t("voice.share.fullscreen");

  return (
    <div ref={ref} className="vs-tile" data-large={large} role="group" aria-label={t("voice.share.stream_of", { name })}>
      <video ref={videoRef} autoPlay muted playsInline data-dim={status !== "live"} onDoubleClick={toggle} />
      {!alone && !isFullscreen && (
        <button
          type="button"
          className="vs-tile-cover"
          onClick={() => focus(large ? null : sharer)}
          onDoubleClick={toggle}
          aria-label={large ? t("voice.share.shrink") : t("voice.share.enlarge", { name })}
        />
      )}
      {status !== "live" && (
        <div className="vs-status" role="status">
          {(status === "connecting" || status === "lost") && <Icon icon="svg-spinners:ring-resize" className="h-5 w-5" />}
          <span className="fw-meta">{t(STATUS_KEY[status])}</span>
          {status === "failed" && (
            <button type="button" className="vs-text-btn vs-watch fw-meta" onClick={retry}>
              {t("common.try_again")}
            </button>
          )}
        </div>
      )}
      <div className="vs-tile-bar">
        <span className="fw-meta min-w-0 truncate">{name}</span>
        {share && <ShareViewers viewers={share.viewers} />}
        <span className="vs-tile-actions">
          {large && (
            <button type="button" className="vs-tile-btn" onClick={toggle} title={fullscreenLabel} aria-label={fullscreenLabel}>
              <Icon icon={isFullscreen ? "solar:quit-full-screen-bold" : "solar:full-screen-bold"} className="h-4 w-4" />
            </button>
          )}
          <button type="button" className="vs-tile-btn" onClick={() => unwatch(sharer)} title={t("voice.share.leave")} aria-label={t("voice.share.leave")}>
            <Icon icon="solar:close-circle-bold" className="h-4 w-4" />
          </button>
        </span>
      </div>
    </div>
  );
}
