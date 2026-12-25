import { Icon } from "@iconify/react";

import { RangeSlider } from "../../ui/RangeSlider";
import { isMacOS } from "../../../utils/platform";
import { Choice } from "./Choice";
import {
  DISCORD_LIMITS,
  GIF_SECONDS,
  MBITS,
  outputWarning,
  type ClipOutput,
  type OutputFormat,
  type OutputQuality,
} from "./output";
import type { Translate } from "./shared";

const FORMATS: { value: OutputFormat; label: string }[] = [
  { value: "mp4", label: "clips.editor.export.video" },
  { value: "gif", label: "clips.editor.export.gif" },
];

const QUALITIES: { value: OutputQuality; label: string; hint: string }[] = [
  { value: "standard", label: "clips.editor.export.standard", hint: "clips.editor.export.standard_hint" },
  { value: "size", label: "clips.editor.export.discord", hint: "clips.editor.export.discord_hint" },
  { value: "bitrate", label: "clips.editor.export.bitrate", hint: "clips.editor.export.bitrate_hint" },
];

const WARNINGS = {
  too_long: "clips.editor.export.too_long",
  poor: "clips.editor.export.poor",
  gif_cut: "clips.editor.export.gif_cut",
};

export function OutputPanel({
  output,
  seconds,
  disabled,
  onChange,
  t,
}: {
  output: ClipOutput;
  seconds: number;
  disabled: boolean;
  onChange: (patch: Partial<ClipOutput>) => void;
  t: Translate;
}) {
  const qualities = QUALITIES.filter((entry) => entry.value !== "bitrate" || !isMacOS());
  const quality = qualities.find((entry) => entry.value === output.quality) ?? qualities[0];
  const warning = outputWarning(output, seconds);

  return (
    <>
      <div className="grid grid-cols-2 gap-2">
        {FORMATS.map((entry) => (
          <Choice
            key={entry.value}
            on={output.format === entry.value}
            disabled={disabled}
            onPick={() => onChange({ format: entry.value })}
          >
            {t(entry.label)}
          </Choice>
        ))}
      </div>

      {output.format === "mp4" && (
        <>
          <div className="flex flex-col gap-2">
            {qualities.map((entry) => (
              <Choice
                key={entry.value}
                on={quality.value === entry.value}
                disabled={disabled}
                onPick={() => onChange({ quality: entry.value })}
              >
                {t(entry.label)}
              </Choice>
            ))}
          </div>
          <p className="font-minecraft text-xs leading-relaxed text-white/50">{t(quality.hint)}</p>

          {quality.value === "size" && (
            <div className="grid grid-cols-3 gap-2">
              {DISCORD_LIMITS.map((megabytes) => (
                <Choice
                  key={megabytes}
                  on={output.megabytes === megabytes}
                  disabled={disabled}
                  onPick={() => onChange({ megabytes })}
                >
                  {`${megabytes} MB`}
                </Choice>
              ))}
            </div>
          )}

          {quality.value === "bitrate" && (
            <div className="flex flex-col gap-2">
              <span className="font-minecraft text-xs tabular-nums text-white">{`${output.mbits} Mbit/s`}</span>
              <RangeSlider
                value={output.mbits}
                onChange={(mbits) => onChange({ mbits })}
                min={MBITS.min}
                max={MBITS.max}
                step={1}
                size="sm"
                showValue={false}
                disabled={disabled}
                label={t("clips.editor.export.bitrate")}
              />
            </div>
          )}
        </>
      )}

      {output.format === "gif" && (
        <p className="font-minecraft text-xs leading-relaxed text-white/50">
          {t("clips.editor.export.gif_hint", { seconds: GIF_SECONDS })}
        </p>
      )}

      {warning && (
        <p className="flex items-start gap-1.5 font-minecraft text-xs leading-snug text-amber-300">
          <Icon icon="solar:danger-triangle-bold" className="mt-px h-3.5 w-3.5 shrink-0" />
          {t(WARNINGS[warning], { seconds: GIF_SECONDS, size: output.megabytes })}
        </p>
      )}
    </>
  );
}
