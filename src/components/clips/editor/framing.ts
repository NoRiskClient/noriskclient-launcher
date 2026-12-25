import type { ClipFraming, ClipShape } from "../../../services/clip-service";
import { SHAPES, clamp } from "./shared.ts";

export const DEFAULT_FRAMING: ClipFraming = { shape: "original", focusX: 0.5, focusY: 0.5, backdrop: false };

export interface Guide {
  left: number;
  top: number;
  width: number;
  height: number;
}

export function shapeRatio(shape: ClipShape): number | null {
  return SHAPES.find((entry) => entry.choice === shape)?.ratio ?? null;
}

export function guideFor(framing: ClipFraming, ratio: number): Guide | null {
  const target = shapeRatio(framing.shape);
  if (!target || ratio <= 0) return null;
  const width = Math.min(1, target / ratio);
  const height = Math.min(1, ratio / target);
  return {
    left: framing.focusX * (1 - width),
    top: framing.focusY * (1 - height),
    width,
    height,
  };
}

export function movedFocus(
  framing: Pick<ClipFraming, "focusX" | "focusY">,
  guide: Guide,
  byX: number,
  byY: number,
): Pick<ClipFraming, "focusX" | "focusY"> {
  const along = (focus: number, by: number, size: number) =>
    size < 1 ? Number(clamp(focus + by / (1 - size), 0, 1).toFixed(4)) : focus;
  return {
    focusX: along(framing.focusX, byX, guide.width),
    focusY: along(framing.focusY, byY, guide.height),
  };
}
