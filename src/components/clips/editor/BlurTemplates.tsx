import { useState } from "react";
import { Icon } from "@iconify/react";

import { cn } from "../../../lib/utils";
import { Choice } from "./Choice";
import { GUI_SCALES, HUD_SPOTS, type HudSpot } from "./hudSpots";
import type { Translate } from "./shared";

export function BlurTemplates({
  disabled,
  onPick,
  t,
}: {
  disabled: boolean;
  onPick: (spot: HudSpot, scale: number | null) => void;
  t: Translate;
}) {
  const [scale, setScale] = useState<number | null>(null);

  return (
    <div className="flex flex-col gap-2 border-t border-white/10 pt-4">
      <span className="font-minecraft text-xs uppercase tracking-wider text-white/50">{t("clips.editor.hud.title")}</span>
      <p className="font-minecraft text-xs leading-relaxed text-white/50">{t("clips.editor.hud.hint")}</p>
      {HUD_SPOTS.map((entry) => (
        <button
          key={entry.spot}
          type="button"
          onClick={() => onPick(entry.spot, scale)}
          disabled={disabled}
          className={cn(
            "group flex items-center gap-2 rounded border border-white/10 bg-black/30 px-2.5 py-2 text-left font-minecraft text-xs leading-tight text-white/80 transition-colors",
            disabled ? "cursor-not-allowed opacity-40" : "hover:border-white/20 hover:bg-white/5 hover:text-white",
          )}
        >
          <Icon icon={entry.icon} className="h-4 w-4 shrink-0 text-white/60" />
          <span className="min-w-0 flex-1 break-words">{t(entry.label)}</span>
          <Icon
            icon="solar:add-circle-bold"
            className={cn("h-4 w-4 shrink-0 text-white/30", !disabled && "group-hover:text-white/70")}
          />
        </button>
      ))}
      <span className="mt-1 font-minecraft text-xs text-white/50">{t("clips.editor.hud.scale")}</span>
      <div className="grid grid-cols-4 gap-1" role="group" aria-label={t("clips.editor.hud.scale")}>
        {GUI_SCALES.map((entry) => (
          <Choice key={entry ?? "auto"} on={scale === entry} disabled={disabled} onPick={() => setScale(entry)}>
            {entry ?? t("clips.editor.hud.auto")}
          </Choice>
        ))}
      </div>
    </div>
  );
}
