import type { ClipZoom } from "../../../services/clip-service";

export const ZOOM_FACTOR = { min: 1.1, max: 4, step: 0.1 };

export const NEW_ZOOM = { factor: 2, focusX: 0.5, focusY: 0.5 };

export interface ZoomWindow {
  left: number;
  top: number;
  size: number;
}

export const WHOLE_PICTURE: ZoomWindow = { left: 0, top: 0, size: 1 };

const EASE_SECONDS = 0.3;

function windowOf(zoom: ClipZoom, factor: number): ZoomWindow {
  const size = 1 / factor;
  return { left: zoom.focusX * (1 - size), top: zoom.focusY * (1 - size), size };
}

export function zoomTarget(zoom: ClipZoom): ZoomWindow {
  return windowOf(zoom, zoom.factor);
}

export function zoomAt(zooms: ClipZoom[], seconds: number): ZoomWindow {
  const zoom = zooms.find((one) => seconds >= one.startSeconds && seconds < one.endSeconds);
  if (!zoom) return WHOLE_PICTURE;
  const ease = Math.min(EASE_SECONDS, (zoom.endSeconds - zoom.startSeconds) / 2);
  const along = Math.max(0, Math.min(1, Math.min(seconds - zoom.startSeconds, zoom.endSeconds - seconds) / ease));
  const eased = along * along * (3 - 2 * along);
  return windowOf(zoom, 1 + (zoom.factor - 1) * eased);
}

export function zoomTransform({ left, top, size }: ZoomWindow): string {
  if (size >= 1) return "";
  return `scale(${1 / size}) translate(${-left * 100}%, ${-top * 100}%)`;
}
