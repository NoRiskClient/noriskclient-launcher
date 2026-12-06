import { useRef, useState, type PointerEvent } from "react";
import { createPortal } from "react-dom";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { cn } from "../../lib/utils";
import { createDoubleTapTracker } from "../../lib/mcreal-reel";
import { clampPan, pinchScale, settleScale } from "../../lib/mcreal-viewer";
import { dismissLook, shouldDismiss } from "../../lib/pull-to-dismiss";
import { findMcRealPost, useMcRealStore } from "../../store/mcreal-store";
import type { McRealImageSlot, McRealPost } from "../../types/mcreal";
import { McRealHeartBursts, useHeartBursts } from "./reel/McRealHeartBursts";
import { McRealRollingNumber } from "./reel/McRealRollingNumber";
import { useMcRealImage } from "./useMcRealImage";
import { useBackHandler } from "../../mobile/useBackHandler";

const TAP_MOVE_PX = 8;
const CLOSE_MS = 200;
const VELOCITY_WINDOW_MS = 90;

interface Point {
  x: number;
  y: number;
}

interface McRealLightboxProps {
  post: McRealPost;
  slot: McRealImageSlot;
  onClose: () => void;
  onLike?: (post: McRealPost) => void;
  onToggleLike?: (post: McRealPost) => void;
}

const distance = (a: Point, b: Point) => Math.hypot(a.x - b.x, a.y - b.y);

export function McRealLightbox({ post: initial, slot, onClose, onLike, onToggleLike }: McRealLightboxProps) {
  const { t } = useTranslation();
  const post = useMcRealStore((state) => findMcRealPost(state, initial.id)) ?? initial;
  const image = useMcRealImage(post.id, slot, true);
  const boxRef = useRef<HTMLDivElement>(null);
  const pointers = useRef(new Map<number, Point>());
  const gesture = useRef<{ scale: number; spread: number; pan: Point; start: Point; moved: boolean; pinched: boolean } | null>(null);
  const samples = useRef<{ at: number; y: number }[]>([]);
  const [taps] = useState(createDoubleTapTracker);
  const [scale, setScale] = useState(1);
  const [pan, setPan] = useState<Point>({ x: 0, y: 0 });
  const [pull, setPull] = useState(0);
  const [settling, setSettling] = useState(false);
  const [closing, setClosing] = useState(false);
  const { burstsRef, burst } = useHeartBursts();
  const height = window.innerHeight;
  const look = dismissLook(pull, height);
  const liked = post.myVote === true;

  const box = () => {
    const rect = boxRef.current?.getBoundingClientRect();
    return { width: rect?.width ?? 0, height: rect?.height ?? 0 };
  };

  const close = () => {
    if (closing) return;
    setSettling(true);
    setClosing(true);
    setPull(height);
    window.setTimeout(onClose, CLOSE_MS);
  };
  useBackHandler(true, close);

  const like = (point: Point) => {
    if (!onLike) return;
    burst(point.x, point.y);
    onLike(post);
  };

  const onPointerDown = (event: PointerEvent<HTMLDivElement>) => {
    event.currentTarget.setPointerCapture(event.pointerId);
    pointers.current.set(event.pointerId, { x: event.clientX, y: event.clientY });
    setSettling(false);
    const [a, b] = [...pointers.current.values()];
    const pinched = pointers.current.size > 1 || !!gesture.current?.pinched;
    gesture.current = {
      scale,
      spread: b ? distance(a, b) : 0,
      pan,
      start: { x: event.clientX, y: event.clientY },
      moved: pinched,
      pinched,
    };
    samples.current = [{ at: event.timeStamp, y: event.clientY }];
  };

  const onPointerMove = (event: PointerEvent<HTMLDivElement>) => {
    const start = gesture.current;
    if (!start || !pointers.current.has(event.pointerId)) return;
    pointers.current.set(event.pointerId, { x: event.clientX, y: event.clientY });
    const [a, b] = [...pointers.current.values()];
    if (b) {
      const next = pinchScale(start.scale, start.spread, distance(a, b));
      setScale(next);
      setPan(clampPan(start.pan, next, box()));
      return;
    }
    const dx = event.clientX - start.start.x;
    const dy = event.clientY - start.start.y;
    if (Math.hypot(dx, dy) > TAP_MOVE_PX) start.moved = true;
    if (!start.moved) return;
    samples.current = [...samples.current.filter((s) => event.timeStamp - s.at < VELOCITY_WINDOW_MS), { at: event.timeStamp, y: event.clientY }];
    if (scale > 1) setPan(clampPan({ x: start.pan.x + dx, y: start.pan.y + dy }, scale, box()));
    else setPull(dy);
  };

  const onPointerUp = (event: PointerEvent<HTMLDivElement>) => {
    const start = gesture.current;
    pointers.current.delete(event.pointerId);
    if (!start) return;
    const remaining = [...pointers.current.values()][0];
    if (remaining) {
      gesture.current = { scale, spread: 0, pan, start: remaining, moved: true, pinched: true };
      return;
    }
    gesture.current = null;
    setSettling(true);

    if (!start.moved) {
      if (taps.tap(event.timeStamp, event.clientX, event.clientY) === "double") like({ x: event.clientX, y: event.clientY });
      return;
    }
    const settled = settleScale(scale);
    setScale(settled);
    setPan(settled === 1 ? { x: 0, y: 0 } : clampPan(pan, settled, box()));
    const first = samples.current[0];
    const velocity = first && event.timeStamp > first.at ? (event.clientY - first.y) / (event.timeStamp - first.at) : 0;
    if (!start.pinched && settled === 1 && shouldDismiss(pull, velocity, height)) close();
    else setPull(0);
  };

  return createPortal(
    <div className="fixed inset-0 z-[960]">
      <div className="mcreal-lightbox absolute inset-0 bg-black" style={{ opacity: closing ? 0 : look.backdrop, transition: settling ? `opacity ${CLOSE_MS}ms` : undefined }} />

      <div
        className="absolute inset-0 flex touch-none items-center justify-center"
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={onPointerUp}
      >
        <div
          ref={boxRef}
          className="mcreal-lightbox-image w-full"
          style={{
            transform: `translate(${pan.x}px, ${pan.y + pull}px) scale(${scale * look.scale})`,
            transition: settling ? `transform ${CLOSE_MS}ms cubic-bezier(0.2, 0.8, 0.3, 1)` : undefined,
          }}
        >
          {image.url && <img src={image.url} alt="" draggable={false} className="w-full object-contain" />}
        </div>
      </div>

      <McRealHeartBursts ref={burstsRef} />

      <div
        className={cn("pointer-events-none absolute inset-x-0 top-0 flex justify-end px-4 transition-opacity", pull > 0 && "opacity-0")}
        style={{ paddingTop: "calc(env(safe-area-inset-top) + 8px)" }}
      >
        <button type="button" className="pointer-events-auto text-white/85" onClick={close} aria-label={t("common.close")}>
          <Icon icon="solar:close-circle-bold" className="h-9 w-9 drop-shadow" />
        </button>
      </div>

      {onToggleLike && (
        <div
          className={cn("pointer-events-none absolute inset-x-0 bottom-0 flex justify-center transition-opacity", pull > 0 && "opacity-0")}
          style={{ paddingBottom: "calc(env(safe-area-inset-bottom) + 20px)" }}
        >
          <button
            type="button"
            onClick={() => onToggleLike(post)}
            aria-pressed={liked}
            aria-label={t("mcreal.vote.up")}
            className="themed-radius pointer-events-auto flex items-center gap-2 bg-white/10 px-5 py-2.5 text-white backdrop-blur-md"
          >
            <Icon icon={liked ? "solar:heart-bold" : "solar:heart-linear"} className={cn("h-7 w-7", liked && "text-red-500")} />
            <McRealRollingNumber value={post.likes} className="fw-name-lg" />
          </button>
        </div>
      )}
    </div>,
    document.body,
  );
}
