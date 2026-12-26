import { useCallback, useLayoutEffect, useRef, useState, type ReactNode, type RefObject } from "react";

import type { ClipZoom } from "../../../services/clip-service";
import { cn } from "../../../lib/utils";
import { movedFocus } from "./framing";
import type { LiveTime } from "./Playhead";
import { holdPointer, useWindowDrag } from "./useWindowDrag";
import { zoomTarget, zoomTransform, type ZoomWindow } from "./zooms";

export function ZoomLayer({
  live,
  windowAt,
  whole,
  layer,
  className,
  children,
}: {
  live: LiveTime;
  windowAt: (seconds: number) => ZoomWindow;
  whole: boolean;
  layer?: RefObject<HTMLDivElement | null>;
  className?: string;
  children: ReactNode;
}) {
  const own = useRef<HTMLDivElement | null>(null);
  const attach = useCallback(
    (element: HTMLDivElement | null) => {
      own.current = element;
      if (layer) (layer as { current: HTMLDivElement | null }).current = element;
    },
    [layer],
  );

  useLayoutEffect(() => {
    const show = () => {
      if (own.current) own.current.style.transform = whole ? "" : zoomTransform(windowAt(live.get()));
    };
    show();
    return live.subscribe(show);
  }, [live, whole, windowAt]);

  return (
    <div ref={attach} data-zoom-layer="" className={cn("absolute inset-0 origin-top-left", className)}>
      {children}
    </div>
  );
}

interface GuideDrag {
  fromX: number;
  fromY: number;
  zoom: ClipZoom;
}

export function ZoomGuide({
  zoom,
  frameRef,
  color,
  disabled,
  label,
  onFocus,
}: {
  zoom: ClipZoom;
  frameRef: RefObject<HTMLDivElement | null>;
  color: string;
  disabled: boolean;
  label: string;
  onFocus: (focus: Pick<ClipZoom, "focusX" | "focusY">) => void;
}) {
  const [drag, setDrag] = useState<GuideDrag | null>(null);
  const { left, top, size } = zoomTarget(zoom);

  useWindowDrag(
    drag,
    (event, { fromX, fromY, zoom }) => {
      const rect = frameRef.current?.getBoundingClientRect();
      if (!rect || rect.width === 0 || rect.height === 0) return;
      const guide = { left, top, width: size, height: size };
      onFocus(movedFocus(zoom, guide, (event.clientX - fromX) / rect.width, (event.clientY - fromY) / rect.height));
    },
    () => setDrag(null),
  );

  return (
    <div
      role="presentation"
      title={label}
      data-zoom-guide=""
      onPointerDown={(event) => {
        event.stopPropagation();
        if (disabled) return;
        holdPointer(event);
        setDrag({ fromX: event.clientX, fromY: event.clientY, zoom });
      }}
      className={cn("absolute border-2", disabled ? "cursor-default" : "cursor-move")}
      style={{
        left: `${left * 100}%`,
        top: `${top * 100}%`,
        width: `${size * 100}%`,
        height: `${size * 100}%`,
        borderColor: color,
        boxShadow: "0 0 0 9999px rgba(0, 0, 0, 0.55)",
      }}
    />
  );
}
