import { Icon } from "@iconify/react";

import { SPEED_ICON, ZOOM_ICON } from "./EffectInspector";
import { EffectSlider } from "./EffectSlider";
import { LONGEST_FADE, type ClipFades } from "./fades";
import type { Translate } from "./shared";

const FADES: { side: keyof ClipFades; label: string }[] = [
  { side: "fadeIn", label: "clips.editor.fade.in" },
  { side: "fadeOut", label: "clips.editor.fade.out" },
];

function AddButton({
  icon,
  label,
  disabled,
  onClick,
}: {
  icon: string;
  label: string;
  disabled: boolean;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={disabled}
      className="group flex items-center gap-2 rounded border border-white/10 bg-black/30 px-2.5 py-2 text-left font-minecraft text-xs leading-tight text-white/80 transition-colors enabled:hover:border-white/20 enabled:hover:bg-white/5 enabled:hover:text-white disabled:cursor-not-allowed disabled:opacity-40"
    >
      <Icon icon={icon} className="h-4 w-4 shrink-0 text-white/60" />
      <span className="min-w-0 flex-1 break-words">{label}</span>
      <Icon icon="solar:add-circle-bold" className="h-4 w-4 shrink-0 text-white/30 group-enabled:group-hover:text-white/70" />
    </button>
  );
}

export function EffectsPanel({
  fades,
  disabled,
  onZoom,
  onSpeed,
  onFades,
  t,
}: {
  fades: ClipFades;
  disabled: boolean;
  onZoom: () => void;
  onSpeed: () => void;
  onFades: (patch: Partial<ClipFades>) => void;
  t: Translate;
}) {
  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-col gap-2">
        <AddButton icon={ZOOM_ICON} label={t("clips.editor.zoom.add")} disabled={disabled} onClick={onZoom} />
        <AddButton icon={SPEED_ICON} label={t("clips.editor.speed.add")} disabled={disabled} onClick={onSpeed} />
      </div>
      {FADES.map(({ side, label }) => (
        <EffectSlider
          key={side}
          label={t(label)}
          shown={fades[side] > 0 ? `${fades[side].toFixed(1)} s` : t("clips.editor.fade.off")}
          value={fades[side]}
          min={0}
          max={LONGEST_FADE}
          step={0.1}
          disabled={disabled}
          onChange={(seconds) => onFades({ [side]: seconds })}
        />
      ))}
      <p className="font-minecraft text-xs leading-relaxed text-white/50">{t("clips.editor.fade.hint")}</p>
    </div>
  );
}
