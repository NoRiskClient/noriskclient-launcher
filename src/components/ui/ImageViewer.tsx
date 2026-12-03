import { useEffect, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { Tooltip } from "./Tooltip";
import { cn } from "../../lib/utils";
import { useZoomPan } from "../../hooks/useZoomPan";
import { isEditableTarget, isGlobalModalOpen } from "../../utils/keyboard-guards";

const ZOOM_BADGE_MS = 900;
const IMAGE_INSET = 16;

export interface ImageSize {
  width: number;
  height: number;
}

interface ImageViewerProps {
  src: string | null;
  placeholder?: string | null;
  icon?: string;
  title: ReactNode;
  subtitle?: ReactNode;
  actions?: ReactNode;
  onClose: () => void;
  position?: { index: number; total: number };
  onNavigate?: (delta: -1 | 1) => void;
  onSize?: (size: ImageSize) => void;
}

export function ImageViewer({
  src,
  placeholder,
  icon = "solar:gallery-bold",
  title,
  subtitle,
  actions,
  onClose,
  position,
  onNavigate,
  onSize,
}: ImageViewerProps) {
  const { t } = useTranslation();
  const [size, setSize] = useState<ImageSize | null>(null);
  const viewer = useZoomPan(src);
  const [zoomBadge, setZoomBadge] = useState(false);
  const shownZoom = useRef({ src, zoom: viewer.zoom });

  useEffect(() => setSize(null), [src]);

  useEffect(() => {
    const previous = shownZoom.current;
    shownZoom.current = { src, zoom: viewer.zoom };
    if (previous.src !== src || previous.zoom === viewer.zoom) return;
    setZoomBadge(true);
    const timer = window.setTimeout(() => setZoomBadge(false), ZOOM_BADGE_MS);
    return () => window.clearTimeout(timer);
  }, [viewer.zoom, src]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (isEditableTarget(e.target) || isGlobalModalOpen()) return;
      if (e.key === "Escape") {
        e.stopImmediatePropagation();
        onClose();
      } else if (e.key === "ArrowLeft") onNavigate?.(-1);
      else if (e.key === "ArrowRight") onNavigate?.(1);
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [onClose, onNavigate]);

  const insideImage = (box: HTMLElement, x: number, y: number) => {
    const rect = box.getBoundingClientRect();
    const width = rect.width - 2 * IMAGE_INSET;
    const height = rect.height - 2 * IMAGE_INSET;
    const ratio = size ? size.width / size.height : width / height;
    const shownWidth = Math.min(width, height * ratio);
    const shownHeight = shownWidth / ratio;
    const left = rect.left + IMAGE_INSET + (width - shownWidth) / 2;
    const top = rect.top + IMAGE_INSET + (height - shownHeight) / 2;
    return x >= left && x <= left + shownWidth && y >= top && y <= top + shownHeight;
  };

  const arrow = (delta: -1 | 1) => (
    <button
      onClick={(e) => {
        e.stopPropagation();
        onNavigate?.(delta);
      }}
      onPointerDown={(e) => e.stopPropagation()}
      aria-label={delta < 0 ? t("common.back") : t("common.next")}
      className={cn(
        "absolute top-1/2 -translate-y-1/2 w-10 h-10 rounded-full flex items-center justify-center bg-black/50 text-white/70 hover:text-white hover:bg-black/70 opacity-60 hover:opacity-100 transition",
        delta < 0 ? "left-3" : "right-3",
      )}
    >
      <Icon icon={delta < 0 ? "solar:alt-arrow-left-linear" : "solar:alt-arrow-right-linear"} className="w-5 h-5" />
    </button>
  );

  return createPortal(
    <div className="fixed inset-0 z-[1100] flex flex-col bg-black/90 backdrop-blur-md select-none animate-in fade-in duration-150">
      <div className="flex items-center gap-3 h-14 px-4 shrink-0 font-minecraft normal-case">
        <Icon icon={icon} className="w-5 h-5 text-white/60 shrink-0" />
        <div className="min-w-0">
          <div className="flex items-center gap-1.5 text-sm text-white">{title}</div>
          <div className="text-xs text-white/45">
            {position && `${position.index + 1} / ${position.total}`}
            {position && subtitle ? " · " : ""}
            {subtitle}
          </div>
        </div>
        <div className="ml-auto flex items-center gap-1">
          {actions}
          {actions && <div className="w-px h-6 bg-white/10 mx-2" />}
          <ImageViewerAction label={t("common.close")} icon="solar:close-circle-bold" onClick={onClose} />
        </div>
      </div>
      <div
        ref={viewer.viewport}
        {...viewer.handlers}
        onClick={(e) => {
          if (viewer.zoom === 1 && !insideImage(e.currentTarget, e.clientX, e.clientY)) onClose();
          else viewer.toggleAt(e.clientX, e.clientY);
        }}
        className={cn(
          "relative flex-1 min-h-0 overflow-hidden touch-none",
          viewer.zoom > 1 ? (viewer.dragging ? "cursor-grabbing" : "cursor-zoom-out") : "cursor-zoom-in",
        )}
      >
        <div
          className={cn("absolute inset-4 pointer-events-none", !viewer.dragging && "transition-transform duration-150 ease-out")}
          style={{ transform: viewer.transform }}
        >
          {placeholder && (
            <img src={placeholder} alt="" draggable={false} className="absolute inset-0 w-full h-full object-contain" />
          )}
          {src && (
            <img
              src={src}
              alt=""
              draggable={false}
              className={cn(
                "absolute inset-0 w-full h-full object-contain transition-opacity duration-300",
                size ? "opacity-100" : "opacity-0",
              )}
              onLoad={(e) => {
                const loaded = { width: e.currentTarget.naturalWidth, height: e.currentTarget.naturalHeight };
                setSize(loaded);
                onSize?.(loaded);
              }}
            />
          )}
        </div>
        {onNavigate && position && position.index > 0 && arrow(-1)}
        {onNavigate && position && position.index < position.total - 1 && arrow(1)}
        <div
          className={cn(
            "absolute top-3 left-1/2 -translate-x-1/2 px-2.5 py-1 rounded-md bg-black/70 text-xs text-white/80 font-minecraft tabular-nums pointer-events-none transition-opacity duration-300",
            zoomBadge ? "opacity-100" : "opacity-0",
          )}
        >
          {Math.round(viewer.zoom * 100)}%
        </div>
      </div>
    </div>,
    document.body,
  );
}

export function ImageViewerAction({
  label,
  icon,
  onClick,
  busy,
  danger,
}: {
  label: string;
  icon: string;
  onClick: () => void;
  busy?: boolean;
  danger?: boolean;
}) {
  return (
    <Tooltip content={label} position="bottom">
      <button
        onClick={onClick}
        disabled={busy}
        aria-label={label}
        className={cn(
          "w-9 h-9 rounded-md flex items-center justify-center transition-colors disabled:opacity-50",
          danger ? "text-rose-300 hover:bg-rose-500/20" : "text-white/70 hover:text-white hover:bg-white/10",
        )}
      >
        <Icon icon={busy ? "svg-spinners:ring-resize" : icon} className={busy ? "w-4 h-4" : "w-5 h-5"} />
      </button>
    </Tooltip>
  );
}
