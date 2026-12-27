import type { ClipEffect, ClipZoom } from "../../../services/clip-service";
import { STILL, edgeOf, meetingAt, needsBoth, sideLook, type Join, type SideLook, type Visible } from "./joins.ts";
import { shakeAt, windowWithin } from "./looks.ts";
import type { TimeView } from "./shared.ts";
import { WHOLE_PICTURE, zoomAt, type ZoomWindow } from "./zooms.ts";

export type Role = "main" | "spare";

export interface Pair {
  spare: "off" | "beside" | "leading";
}

export interface Scene {
  joins: Join[];
  view: TimeView;
  zooms: ClipZoom[];
  effects: ClipEffect[];
  visible: Visible;
}

export interface Shown extends SideLook {
  seconds: number;
  picture: ZoomWindow;
  paired: boolean;
}

export function shownBy(scene: Scene, role: Role, pair: Pair, live: number): Shown {
  const { joins, view, zooms, effects, visible } = scene;
  const meeting = pair.spare === "off" ? null : meetingAt(joins, view, live);
  const paired = meeting !== null && needsBoth(meeting.join.kind);
  const leads = pair.spare === "leading" ? role === "spare" : role === "main";
  let seconds = live;
  let look = STILL;
  if (meeting && paired) {
    const side = leads ? meeting.side : meeting.side === "before" ? "after" : "before";
    if (!leads) seconds = edgeOf(meeting.join, side);
    look = sideLook(meeting, side, visible);
    if (role === "main") look = { ...look, opacity: 1 };
  }
  if (role === "spare" && !leads && !paired) look = { ...look, opacity: 0 };
  const picture = [shakeAt(effects, seconds), look.window].reduce<ZoomWindow>(
    (outer, inner) => windowWithin(inner, outer),
    zoomAt(zooms, seconds) ?? WHOLE_PICTURE,
  );
  return { ...look, seconds, picture, paired };
}
