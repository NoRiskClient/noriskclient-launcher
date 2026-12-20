import { useTranslation } from "react-i18next";
import { useShareStore } from "../../store/share-store";
import { useVoiceStore } from "../../store/voice-store";
import { shareOf } from "../../lib/share";
import { useCanWatch, usePlayerName } from "./hooks";
import "./share.css";

export function LiveBadge({ sharer, insideButton = false }: { sharer: string; insideButton?: boolean }) {
  const { t } = useTranslation();
  const isLive = useVoiceStore((s) => s.view.calls.some((call) => shareOf(call, sharer)));
  const watchable = useCanWatch(sharer);
  const watch = useShareStore((s) => s.watch);
  const name = usePlayerName(sharer);
  if (!isLive) return null;
  const onClick = watchable ? () => watch(sharer) : undefined;
  if (insideButton || !onClick)
    return (
      <span className="vs-live" onClick={onClick}>
        {t("voice.share.live")}
      </span>
    );
  const label = t("voice.share.watch_name", { name });
  return (
    <button type="button" className="vs-live" onClick={onClick} title={label} aria-label={label}>
      {t("voice.share.live")}
    </button>
  );
}
