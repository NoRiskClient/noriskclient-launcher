import { Icon } from "@iconify/react";
import type { ReactNode } from "react";

import type { ClipSpeed, ClipZoom, Span } from "../../../services/clip-service";
import { cn } from "../../../lib/utils";
import { ClipIconButton } from "../ClipIconButton";
import { CARD } from "./EditorLayout";
import { EffectSlider } from "./EffectSlider";
import { PanelTitle } from "./Inspector";
import { formatTime, type TimeView, type Translate } from "./shared";
import { SPEED_RATES } from "./speeds";
import { ZOOM_FACTOR } from "./zooms";

export const ZOOM_ICON = "solar:magnifer-zoom-in-bold";
export const SPEED_ICON = "solar:stopwatch-bold";

interface Shared {
  index: number;
  view: TimeView;
  accent: string;
  busy: boolean;
  onDrop: () => void;
  t: Translate;
}

function EffectInspector({
  icon,
  name,
  hint,
  span,
  view,
  accent,
  busy,
  onDrop,
  t,
  children,
}: Omit<Shared, "index"> & { icon: string; name: string; hint: string; span: Span; children: ReactNode }) {
  return (
    <aside className={CARD}>
      <PanelTitle color={accent}>{t("clips.editor.inspector")}</PanelTitle>
      <div className="custom-scrollbar flex min-h-0 flex-1 flex-col gap-5 overflow-y-auto overflow-x-hidden p-4">
        <div className="flex items-center gap-2 rounded border border-white/20 bg-white/10 px-3 py-2">
          <Icon icon={icon} className="h-4 w-4 shrink-0" style={{ color: accent }} />
          <span className="min-w-0 flex-1 truncate font-minecraft text-sm text-white">{name}</span>
          <ClipIconButton
            icon="solar:trash-bin-trash-bold"
            label={t("clips.editor.effects.remove")}
            tone="danger"
            tooltipPosition="bottom"
            onClick={onDrop}
            disabled={busy}
          />
        </div>
        <p className="-mt-2 flex items-center gap-2 font-minecraft text-xs text-white/50">
          <Icon icon="solar:clock-circle-bold" className="h-3.5 w-3.5 shrink-0" />
          {t("clips.editor.overlay.window", {
            from: formatTime(view.toView(span.startSeconds)),
            to: formatTime(view.toView(span.endSeconds)),
          })}
        </p>
        {children}
        <p className="font-minecraft text-xs leading-relaxed text-white/50">{hint}</p>
      </div>
    </aside>
  );
}

export function ZoomInspector({
  zoom,
  onEdit,
  ...shared
}: Shared & { zoom: ClipZoom; onEdit: (patch: Partial<ClipZoom>) => void }) {
  const { index, busy, t } = shared;
  return (
    <EffectInspector
      {...shared}
      icon={ZOOM_ICON}
      name={t("clips.editor.zoom.name", { index: index + 1 })}
      hint={t("clips.editor.zoom.hint")}
      span={zoom}
    >
      <EffectSlider
        label={t("clips.editor.zoom.factor")}
        shown={`${zoom.factor.toFixed(1)}x`}
        value={zoom.factor}
        {...ZOOM_FACTOR}
        disabled={busy}
        onChange={(factor) => onEdit({ factor })}
      />
      <EffectSlider
        label={t("clips.editor.zoom.across")}
        value={zoom.focusX}
        min={0}
        max={1}
        step={0.01}
        disabled={busy}
        onChange={(focusX) => onEdit({ focusX })}
      />
      <EffectSlider
        label={t("clips.editor.zoom.down")}
        value={zoom.focusY}
        min={0}
        max={1}
        step={0.01}
        disabled={busy}
        onChange={(focusY) => onEdit({ focusY })}
      />
    </EffectInspector>
  );
}

export function SpeedInspector({
  speed,
  onEdit,
  ...shared
}: Shared & { speed: ClipSpeed; onEdit: (patch: Partial<ClipSpeed>) => void }) {
  const { index, accent, busy, t } = shared;
  return (
    <EffectInspector
      {...shared}
      icon={SPEED_ICON}
      name={t("clips.editor.speed.name", { index: index + 1 })}
      hint={t("clips.editor.speed.hint")}
      span={speed}
    >
      <div className="flex flex-col gap-2">
        <span className="font-minecraft text-xs uppercase tracking-wider text-white/50">
          {t("clips.editor.speed.rate")}
        </span>
        <div className="grid grid-cols-3 gap-2">
          {SPEED_RATES.map((rate) => {
            const active = rate === speed.rate;
            return (
              <button
                key={rate}
                type="button"
                aria-pressed={active}
                disabled={busy}
                onClick={() => onEdit({ rate })}
                className={cn(
                  "rounded border px-2 py-1.5 font-minecraft text-xs tabular-nums transition-colors disabled:cursor-not-allowed disabled:opacity-40",
                  active
                    ? "border-white/20 bg-white/10 text-white"
                    : "border-white/10 bg-black/30 text-white/60 enabled:hover:border-white/20 enabled:hover:text-white",
                )}
                style={active ? { borderColor: accent } : undefined}
              >
                {`${rate}x`}
              </button>
            );
          })}
        </div>
      </div>
    </EffectInspector>
  );
}
