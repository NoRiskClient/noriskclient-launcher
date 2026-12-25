import { RangeSlider } from "../../ui/RangeSlider";
import { LONGEST_FADE, type ClipFades } from "./fades";
import type { Translate } from "./shared";

const FADES: { side: keyof ClipFades; label: string }[] = [
  { side: "fadeIn", label: "clips.editor.fade.in" },
  { side: "fadeOut", label: "clips.editor.fade.out" },
];

export function EffectsPanel({
  fades,
  disabled,
  onFades,
  t,
}: {
  fades: ClipFades;
  disabled: boolean;
  onFades: (patch: Partial<ClipFades>) => void;
  t: Translate;
}) {
  return (
    <div className="flex flex-col gap-4">
      {FADES.map(({ side, label }) => (
        <div key={side} className="flex flex-col gap-2">
          <div className="flex items-baseline justify-between gap-2">
            <span className="min-w-0 truncate font-minecraft text-xs uppercase tracking-wider text-white/50">
              {t(label)}
            </span>
            <span className="shrink-0 font-minecraft text-xs tabular-nums text-white">
              {fades[side] > 0 ? `${fades[side].toFixed(1)} s` : t("clips.editor.fade.off")}
            </span>
          </div>
          <RangeSlider
            value={fades[side]}
            onChange={(seconds) => onFades({ [side]: Number(seconds.toFixed(1)) })}
            min={0}
            max={LONGEST_FADE}
            step={0.1}
            size="sm"
            showValue={false}
            disabled={disabled}
            label={t(label)}
          />
        </div>
      ))}
      <p className="font-minecraft text-xs leading-relaxed text-white/50">{t("clips.editor.fade.hint")}</p>
    </div>
  );
}
