import { RangeSlider } from "../../ui/RangeSlider";

export function EffectSlider({
  label,
  shown,
  value,
  min,
  max,
  step,
  disabled,
  onChange,
}: {
  label: string;
  shown?: string;
  value: number;
  min: number;
  max: number;
  step: number;
  disabled: boolean;
  onChange: (value: number) => void;
}) {
  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-baseline justify-between gap-2">
        <span className="min-w-0 truncate font-minecraft text-xs uppercase tracking-wider text-white/50">{label}</span>
        {shown && <span className="shrink-0 font-minecraft text-xs tabular-nums text-white">{shown}</span>}
      </div>
      <RangeSlider
        value={value}
        onChange={(next) => onChange(Number(next.toFixed(2)))}
        min={min}
        max={max}
        step={step}
        size="sm"
        showValue={false}
        disabled={disabled}
        label={label}
      />
    </div>
  );
}
