import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { useShareStore } from "../../store/share-store";
import { useVoiceStore } from "../../store/voice-store";
import { shareBlock, type ShareAvailability, type ShareSource } from "../../lib/share";
import type { CallView } from "../../lib/voice-call";
import { Modal } from "../ui/Modal";
import { SegmentedControl } from "../ui/SegmentedControl";
import { QualityMenu } from "./QualityMenu";
import { useShareSources } from "./useShareSources";

type Kind = ShareSource["kind"];

const KIND_ICON: Record<Kind, string> = { window: "solar:window-frame-linear", screen: "solar:monitor-linear" };

function SourceCard({ name, icon, image, selected, onPick }: { name: string; icon: string; image: string | null | undefined; selected: boolean; onPick: () => void }) {
  return (
    <button type="button" className="vs-source" aria-pressed={selected} onClick={onPick} title={name}>
      <span className="vs-source-image">
        {image ? <img src={image} alt="" draggable={false} /> : <Icon icon={image === null ? icon : "svg-spinners:ring-resize"} className="fw-faint h-5 w-5" />}
      </span>
      <span className="fw-meta block w-full truncate">{name}</span>
    </button>
  );
}

function Message({ icon, title, text }: { icon: string; title: string; text?: string }) {
  return (
    <div className="m-auto flex max-w-sm flex-col items-center px-6 py-8 text-center">
      <span className="fw-icon-tile mb-3">
        <Icon icon={icon} className="h-6 w-6" />
      </span>
      <p className="fw-name-lg fw-ink">{title}</p>
      {text && <p className="fw-meta fw-muted mt-1.5">{text}</p>}
    </div>
  );
}

export function SharePicker({ call, availability, onClose }: { call: CallView; availability: ShareAvailability; onClose: () => void }) {
  const { t } = useTranslation();
  const me = useVoiceStore((s) => s.view.me);
  const own = useShareStore((s) => s.own);
  const start = useShareStore((s) => s.start);
  const block = shareBlock(availability, call, me);
  const { sources, thumbnails } = useShareSources(!block);
  const [kind, setKind] = useState<Kind>("window");
  const [picked, setPicked] = useState<ShareSource | null>(null);
  const [quality, setQuality] = useState(own.quality);
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const bodyRef = useRef<HTMLDivElement>(null);
  const listed = sources?.filter((source) => source.kind === kind) ?? [];

  useEffect(() => bodyRef.current?.focus(), []);

  useEffect(() => {
    if (!picked || !sources || sources.some((source) => source.id === picked.id)) return;
    setPicked(null);
    setProblem("voice.share.source_gone");
  }, [sources, picked]);

  const pick = (source: ShareSource) => {
    setPicked(source);
    setProblem(null);
  };

  const goLive = async () => {
    if (!picked || busy) return;
    setBusy(true);
    const failure = await start(picked, quality);
    if (!failure) return onClose();
    setBusy(false);
    setPicked(null);
    setProblem(failure);
  };

  const footer = (
    <div className="flex flex-wrap items-center gap-x-1 gap-y-3">
      <p className="fw-meta basis-full text-[var(--fw-danger)] empty:hidden" role="status">
        {problem && t(problem)}
      </p>
      <span className="fw-meta fw-muted">{t("voice.share.quality")}</span>
      <QualityMenu quality={quality} onPick={setQuality} />
      <button type="button" className="fw-btn fw-btn-ghost ml-auto" disabled={!picked || busy} onClick={() => void goLive()}>
        <Icon icon={busy ? "svg-spinners:ring-resize" : "mdi:monitor-share"} className="h-4 w-4" />
        {own.phase === "idle" ? t("voice.share.go_live") : t("voice.share.switch")}
      </button>
    </div>
  );

  return createPortal(
    <Modal
      title={t("voice.share.start")}
      titleIcon={<Icon icon="mdi:monitor-share" className="h-5 w-5" />}
      onClose={onClose}
      width="lg"
      className="select-none"
      footer={block ? undefined : footer}
    >
      <div ref={bodyRef} tabIndex={-1} className="vs-picker">
        {block ? (
          <Message icon="solar:monitor-linear" title={t(`voice.share.blocked.${block}.title`)} text={t(`voice.share.blocked.${block}.text`)} />
        ) : (
          <>
            <SegmentedControl
              stretch
              ariaLabel={t("voice.share.start")}
              options={[
                { value: "window", label: t("voice.share.windows") },
                { value: "screen", label: t("voice.share.screens") },
              ]}
              value={kind}
              onChange={(value: Kind) => setKind(value)}
            />
            <div className="vs-sources fw-scroll">
              {!sources ? (
                <p className="fw-meta fw-faint m-auto">{t("voice.share.loading")}</p>
              ) : listed.length === 0 ? (
                <Message icon={KIND_ICON[kind]} title={t("voice.share.empty")} />
              ) : (
                <div className="vs-source-grid">
                  {listed.map((source, index) => (
                    <SourceCard
                      key={source.id}
                      name={kind === "screen" ? t("voice.share.screen_number", { number: index + 1 }) : source.title}
                      icon={KIND_ICON[kind]}
                      image={thumbnails[source.id]}
                      selected={picked?.id === source.id}
                      onPick={() => pick(source)}
                    />
                  ))}
                </div>
              )}
            </div>
          </>
        )}
      </div>
    </Modal>,
    document.querySelector(".fw-root") ?? document.body,
  );
}
