import { Icon } from "@iconify/react";

import { Tooltip } from "../../ui/Tooltip";
import { cn } from "../../../lib/utils";
import { Lane } from "./Timeline";
import { MARKER_LOOK, type Moment } from "./markers";
import { formatTick, type TimeView, type Translate } from "./shared";

export function MarkerLane({
  moments,
  view,
  from,
  to,
  color,
  onScrub,
  onJump,
  t,
}: {
  moments: Moment[];
  view: TimeView;
  from: number;
  to: number;
  color: string;
  onScrub: (clientX: number) => void;
  onJump: (seconds: number) => void;
  t: Translate;
}) {
  return (
    <Lane icon="solar:flag-bold" name={t("clips.editor.marker.lane")} tint={color} height="h-8" onScrub={onScrub}>
      {moments.map((moment) => {
        const look = MARKER_LOOK[moment.markers[0].kind];
        const what = moment.markers
          .map((marker) => [t(MARKER_LOOK[marker.kind].name), marker.label].filter(Boolean).join(" · "))
          .join(", ");
        const label = t("clips.editor.marker.around", { what, time: formatTick(view.toView(moment.atSeconds), 1) });
        return (
          <div
            key={moment.atSeconds}
            className={cn(
              "absolute inset-y-0 z-30 flex -translate-x-1/2 items-center hover:z-40",
              (moment.atSeconds < from || moment.atSeconds > to) && "opacity-40",
            )}
            style={{ left: `clamp(0.75rem, ${view.percent(moment.atSeconds)}%, calc(100% - 0.75rem))` }}
          >
            <Tooltip content={label} position="top">
              <button
                type="button"
                aria-label={label}
                onPointerDown={(event) => event.stopPropagation()}
                onClick={() => onJump(moment.atSeconds)}
                className="relative flex h-6 w-6 items-center justify-center rounded-full border bg-black/80 transition-transform hover:scale-110 focus:outline-none focus-visible:ring-2 focus-visible:ring-white/60"
                style={{ borderColor: look.color, color: look.color }}
              >
                <Icon icon={look.icon} className="h-3.5 w-3.5" />
                {moment.markers.length > 1 && (
                  <span className="absolute -right-1.5 -top-1 rounded-full bg-black px-1 font-minecraft text-[9px] leading-3 text-white">
                    {moment.markers.length}
                  </span>
                )}
              </button>
            </Tooltip>
          </div>
        );
      })}
    </Lane>
  );
}
