import { useState } from "react";
import { useTranslation } from "react-i18next";

import type { GameOption } from "../../../types/gameOptions";
import { isReadOnlyOption } from "../../../utils/game-options";
import {
  optionControl,
  quoteLike,
  sliderLabel,
  sliderValue,
  TEXT_CONTROL,
  unquote,
} from "../../../utils/game-option-catalog";
import { SearchStyleInput } from "../../ui/Input";
import { RangeSlider } from "../../ui/RangeSlider";
import { Select } from "../../ui/Select";
import { ToggleSwitch } from "../../ui/ToggleSwitch";
import { KeybindInput } from "./KeybindInput";

interface GameOptionControlProps {
  option: GameOption;
  label: string;
  onEdit: (key: string, value: string) => void;
}

export function GameOptionControl({ option, label, onEdit }: GameOptionControlProps) {
  const { t } = useTranslation();
  const { key, value } = option;
  const [startedAsText] = useState(() => optionControl(key, value).type === "text");
  const control = startedAsText ? TEXT_CONTROL : optionControl(key, value);

  if (control.type === "toggle") {
    return <ToggleSwitch checked={value === "true"} onChange={(checked) => onEdit(key, String(checked))} size="sm" />;
  }

  if (control.type === "keybind") {
    return <KeybindInput value={value} label={label} onChange={(next) => onEdit(key, next)} />;
  }

  if (control.type === "choice") {
    return (
      <Select
        size="sm"
        variant="secondary"
        className="w-full"
        value={unquote(value)}
        options={control.choices.map((choice) => ({
          value: choice.value,
          label: t(`profiles.settings.gameOptions.choices.${choice.label}`),
        }))}
        onChange={(next) => onEdit(key, quoteLike(value, next))}
      />
    );
  }

  if (control.type === "slider") {
    const commit = (next: number) => onEdit(key, sliderValue(value, next));
    return (
      <div className="flex w-full items-center gap-4">
        <RangeSlider
          value={Number(value)}
          min={control.min}
          max={control.max}
          step={control.step}
          onChange={commit}
          onChangeEnd={commit}
          showValue={false}
          size="sm"
          className="-mb-4 -mt-2"
        />
        <span className="w-20 shrink-0 text-right font-minecraft text-sm tabular-nums text-white">
          {sliderLabel(control.format, Number(value), {
            auto: t("profiles.settings.gameOptions.choices.auto"),
            unlimited: t("profiles.settings.gameOptions.choices.unlimited"),
          })}
        </span>
      </div>
    );
  }

  return (
    <SearchStyleInput
      value={value}
      placeholder=""
      aria-label={label}
      disabled={isReadOnlyOption(key)}
      onChange={(event) => onEdit(key, event.target.value)}
      className="text-sm"
    />
  );
}
