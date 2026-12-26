import { useSyncExternalStore } from "react";

import { fittedFades, type ClipFades } from "./fades";
import type { LiveTime } from "./Playhead";
import type { TimeView } from "./shared";

export function FadeCover({ live, level }: { live: LiveTime; level: (seconds: number) => number }) {
  const shown = level(useSyncExternalStore(live.subscribe, live.get));
  if (shown >= 1) return null;
  return <div data-fade-cover="" className="pointer-events-none absolute inset-0 bg-black" style={{ opacity: 1 - shown }} />;
}

export function FadeMarks({ fades, view, from, to }: { fades: ClipFades; view: TimeView; from: number; to: number }) {
  if (view.length <= 0) return null;
  const { fadeIn, fadeOut } = fittedFades(fades, view.toView(to) - view.toView(from));
  const width = (seconds: number) => `${(seconds / view.length) * 100}%`;
  return (
    <div className="pointer-events-none absolute inset-0">
      {fadeIn > 0 && (
        <div
          className="absolute inset-y-0 bg-black/70"
          style={{ left: `${view.percent(from)}%`, width: width(fadeIn), clipPath: "polygon(0 0, 100% 0, 0 100%)" }}
        />
      )}
      {fadeOut > 0 && (
        <div
          className="absolute inset-y-0 bg-black/70"
          style={{ right: `${100 - view.percent(to)}%`, width: width(fadeOut), clipPath: "polygon(0 0, 100% 0, 100% 100%)" }}
        />
      )}
    </div>
  );
}
