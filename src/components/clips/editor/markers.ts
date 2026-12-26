import type { ClipMarker, ClipMarkerKind } from "../../../services/clip-service";
import type { TimeView } from "./shared";

export interface Moment {
  atSeconds: number;
  markers: ClipMarker[];
}

export const MARKER_LOOK: Record<ClipMarkerKind, { icon: string; name: string; color: string }> = {
  death: { icon: "mdi:skull", name: "clips.editor.marker.death", color: "#f87171" },
  kill: { icon: "mdi:sword-cross", name: "clips.editor.marker.kill", color: "#4ade80" },
  advancement: { icon: "solar:cup-star-bold", name: "clips.editor.marker.advancement", color: "#fbbf24" },
};

const SAME_MOMENT = 0.05;

export function momentsOf(markers: ClipMarker[] | undefined, duration: number): Moment[] {
  const usable = (markers ?? [])
    .filter(
      (marker) =>
        Object.keys(MARKER_LOOK).includes(marker.kind) &&
        Number.isFinite(marker.atSeconds) &&
        marker.atSeconds >= 0 &&
        marker.atSeconds <= duration,
    )
    .sort((a, b) => a.atSeconds - b.atSeconds);
  const out: Moment[] = [];
  for (const marker of usable) {
    const last = out[out.length - 1];
    if (last && marker.atSeconds - last.atSeconds <= SAME_MOMENT) last.markers.push(marker);
    else out.push({ atSeconds: marker.atSeconds, markers: [marker] });
  }
  return out;
}

export function shownMoments(moments: Moment[], view: TimeView): Moment[] {
  return moments.filter(
    ({ atSeconds }) => !view.holes.some((hole) => atSeconds >= hole.startSeconds && atSeconds < hole.endSeconds),
  );
}

export function nextMoment(moments: Moment[], at: number, by: 1 | -1, slack: number): Moment | null {
  if (by > 0) return moments.find((moment) => moment.atSeconds > at + SAME_MOMENT) ?? null;
  return [...moments].reverse().find((moment) => moment.atSeconds < at - slack) ?? null;
}
