import type { ClipMotion, ClipOverlay, ClipTextVertical } from "../../../services/clip-service";
import { Icon } from "@iconify/react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { cn } from "../../../lib/utils";
import { toHex } from "./shared";
import { holdPointer } from "./useWindowDrag";
import { MovingSticker, useSheet, type StickerClock } from "./MovingSticker";
import { REFERENCE_HEIGHT, arrowShape, atReference, blurSigma } from "./overlayGeometry";
import { StyledText } from "./StyledText";
import { recipeOf } from "./textLook";

const JUSTIFY: Record<ClipTextVertical, string> = {
  top: "justify-start",
  center: "justify-center",
  bottom: "justify-end",
};

function OverlayArt({
  overlay,
  ratio,
  picture,
  sheet,
  motion,
  clock,
}: {
  overlay: ClipOverlay;
  ratio: number;
  picture?: string | null;
  sheet: HTMLCanvasElement | null;
  motion?: ClipMotion;
  clock: StickerClock;
}) {
  if (overlay.kind === "sticker") {
    if (picture === null) {
      return (
        <span className="pointer-events-none absolute inset-0 flex items-center justify-center">
          <Icon icon="solar:danger-triangle-bold" className="h-6 w-6 text-amber-300" />
        </span>
      );
    }
    if (motion) {
      return sheet && <MovingSticker sheet={sheet} motion={motion} clock={clock} from={overlay.startSeconds} />;
    }
    return picture ? (
      <img
        src={convertFileSrc(picture)}
        alt=""
        draggable={false}
        className="pointer-events-none absolute -inset-0.5 h-[calc(100%+4px)] w-[calc(100%+4px)] max-w-none object-contain"
      />
    ) : null;
  }

  if (overlay.kind === "box") {
    return (
      <span
        className="pointer-events-none absolute inset-0"
        style={{ backgroundColor: toHex(overlay.colour) }}
      />
    );
  }

  const width = Math.max(1, overlay.width * REFERENCE_HEIGHT * ratio);
  const height = Math.max(1, overlay.height * REFERENCE_HEIGHT);

  if (overlay.kind === "arrow") {
    const arrow = arrowShape(width, height, overlay.thickness, overlay.towards);
    const point = ([x, y]: [number, number]) => `${x},${y}`;
    const colour = toHex(overlay.colour);
    return (
      <svg
        aria-hidden="true"
        viewBox={`0 0 ${width} ${height}`}
        preserveAspectRatio="none"
        className="pointer-events-none absolute inset-0 h-full w-full"
      >
        <line
          x1={arrow.tail[0]}
          y1={arrow.tail[1]}
          x2={arrow.neck[0]}
          y2={arrow.neck[1]}
          stroke={colour}
          strokeWidth={arrow.thickness}
        />
        <polygon
          points={`${point(arrow.tip)} ${point(arrow.wings[0])} ${point(arrow.wings[1])}`}
          fill={colour}
        />
      </svg>
    );
  }

  if (overlay.kind === "text" && overlay.content.trim() !== "") {
    if (recipeOf(overlay.style)) return <StyledText overlay={overlay} ratio={ratio} />;
    return (
      <div
        aria-hidden="true"
        className={cn(
          "pointer-events-none absolute inset-0 flex flex-col overflow-hidden whitespace-pre-wrap break-all",
          JUSTIFY[overlay.vertical],
        )}
        style={{
          textAlign: overlay.align,
          color: toHex(overlay.colour),
          fontFamily: "SmallCaps, monospace",
          fontSize: atReference(overlay.size),
          letterSpacing: "normal",
          lineHeight: 1,
        }}
      >
        {overlay.content.trim()}
      </div>
    );
  }

  return null;
}

export function OverlayBox({
  overlay,
  ratio,
  picture,
  motion,
  clock,
  active,
  visible,
  clean,
  color,
  label,
  disabled,
  onPick,
  onGrab,
}: {
  overlay: ClipOverlay;
  ratio: number;
  picture?: string | null;
  motion?: ClipMotion;
  clock: StickerClock;
  active: boolean;
  visible: boolean;
  clean: boolean;
  color: string;
  label: string;
  disabled: boolean;
  onPick: () => void;
  onGrab: (mode: "move" | "resize", event: { clientX: number; clientY: number }) => void;
}) {
  const { sheet, broken } = useSheet(motion ? picture : null);
  const lost = picture === null || broken;
  const blank = overlay.kind === "text" ? overlay.content.trim() === "" : overlay.kind === "sticker" && lost;
  if (clean && (!visible || blank)) return null;

  return (
    <div
      role="button"
      tabIndex={0}
      aria-label={label}
      aria-pressed={active}
      onPointerDown={(event) => {
        event.preventDefault();
        event.stopPropagation();
        if (disabled) return;
        holdPointer(event);
        onGrab("move", event);
      }}
      onClick={(event) => {
        event.stopPropagation();
        onPick();
      }}
      onKeyDown={(event) => {
        if (event.key !== "Enter" && event.key !== " ") return;
        event.preventDefault();
        onPick();
      }}
      className={cn(
        "absolute rounded-sm border-2 transition-colors focus:outline-none",
        disabled ? "cursor-not-allowed" : "cursor-move",
        clean
          ? "border-transparent"
          : active
            ? "bg-white/5"
            : "border-white/40 bg-black/10 hover:border-white/70",
        blank && "border-dashed",
        !visible && "opacity-40",
      )}
      style={{
        left: `${overlay.left * 100}%`,
        top: `${overlay.top * 100}%`,
        width: `${overlay.width * 100}%`,
        height: `${overlay.height * 100}%`,
        backdropFilter:
          overlay.kind === "blur"
            ? `blur(calc(${blurSigma(overlay.strength)} * ${atReference(1)}))`
            : undefined,
        borderColor: clean ? undefined : blank ? "#fcd34d" : active ? color : undefined,
        boxShadow: active && !clean ? `0 0 10px ${color}80` : undefined,
      }}
    >
      <OverlayArt
        overlay={overlay}
        ratio={ratio}
        picture={lost ? null : picture}
        sheet={sheet}
        motion={motion}
        clock={clock}
      />

      {!clean && (
        <span
          role="presentation"
          onPointerDown={(event) => {
            event.preventDefault();
            event.stopPropagation();
            if (disabled) return;
            holdPointer(event);
            onGrab("resize", event);
          }}
          className={cn(
            "absolute -bottom-1 -right-1 h-3.5 w-3.5 rounded-sm border border-black/50",
            !disabled && "cursor-nwse-resize",
          )}
          style={{ backgroundColor: active ? color : "rgba(255, 255, 255, 0.7)" }}
        />
      )}
    </div>
  );
}
