import { Icon } from "@iconify/react";

import type { ClipZoom } from "../../../services/clip-service";
import { ClipIconButton } from "../ClipIconButton";
import { CARD } from "./EditorLayout";
import { EffectSlider } from "./EffectSlider";
import { PanelTitle } from "./Inspector";
import { formatTime, type TimeView, type Translate } from "./shared";
import { ZOOM_FACTOR } from "./zooms";

export const ZOOM_ICON = "solar:magnifer-zoom-in-bold";

export function ZoomInspector({
  zoom,
  index,
  view,
  accent,
  busy,
  onEdit,
  onDrop,
  t,
}: {
  zoom: ClipZoom;
  index: number;
  view: TimeView;
  accent: string;
  busy: boolean;
  onEdit: (patch: Partial<ClipZoom>) => void;
  onDrop: () => void;
  t: Translate;
}) {
  return (
    <aside className={CARD}>
      <PanelTitle color={accent}>{t("clips.editor.inspector")}</PanelTitle>
      <div className="custom-scrollbar flex min-h-0 flex-1 flex-col gap-5 overflow-y-auto overflow-x-hidden p-4">
        <div className="flex items-center gap-2 rounded border border-white/20 bg-white/10 px-3 py-2">
          <Icon icon={ZOOM_ICON} className="h-4 w-4 shrink-0" style={{ color: accent }} />
          <span className="min-w-0 flex-1 truncate font-minecraft text-sm text-white">
            {t("clips.editor.zoom.name", { index: index + 1 })}
          </span>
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
            from: formatTime(view.toView(zoom.startSeconds)),
            to: formatTime(view.toView(zoom.endSeconds)),
          })}
        </p>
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
        <p className="font-minecraft text-xs leading-relaxed text-white/50">{t("clips.editor.zoom.hint")}</p>
      </div>
    </aside>
  );
}
