import { useCallback, useEffect, useLayoutEffect, useRef, useState, type MouseEvent, type PointerEvent, type ReactNode, type WheelEvent } from "react";
import { Icon } from "@iconify/react";
import { cn } from "../../../lib/utils";
import { useTranslation } from "react-i18next";
import { createDoubleTapTracker, DOUBLE_TAP_MS } from "../../../lib/mcreal-reel";
import { DESK, fitReel, isFreshWheel, releaseTarget, resist, slideLook, springStep, type ReelFit } from "../../../lib/mcreal-desk";
import type { McRealImageSlot, McRealPost } from "../../../types/mcreal";
import { McRealHeartBursts, useHeartBursts } from "../reel/McRealHeartBursts";
import { McRealDeskSlide } from "./McRealDeskSlide";

const BEHIND = 1;
const AHEAD = 2;
const RAIL_RESERVE = 72;

interface McRealDeskReelProps {
  posts: McRealPost[];
  index: number;
  onIndexChange: (index: number) => void;
  isOwn: (post: McRealPost) => boolean;
  locked: (post: McRealPost) => boolean;
  onLike: (post: McRealPost) => void;
  onOpenImage: (post: McRealPost, slot: McRealImageSlot) => void;
  rail: (post: McRealPost, slideHeight: number) => ReactNode;
}

const DOT_REACH = 3;
export function McRealDeskReel({ posts, index, onIndexChange, isOwn, locked, onLike, onOpenImage, rail }: McRealDeskReelProps) {
  const { t } = useTranslation();
  const areaRef = useRef<HTMLDivElement>(null);
  const reelRef = useRef<HTMLDivElement>(null);
  const slidesRef = useRef(new Map<number, HTMLDivElement>());
  const [fit, setFit] = useState<ReelFit>({ width: 0, slide: 0, height: 0 });
  const fitRef = useRef(fit);
  const spring = useRef({ position: index, velocity: 0 });
  const target = useRef(index);
  const frame = useRef<number | null>(null);
  const lastFrame = useRef(0);
  const lastWheel = useRef(Number.NEGATIVE_INFINITY);
  const kickReturn = useRef<number | null>(null);
  const drag = useRef<{ startY: number; origin: number; position: number; active: boolean; samples: [number, number][] } | null>(null);
  const suppressClick = useRef(false);
  const pendingOpen = useRef<number | null>(null);
  const [taps] = useState(createDoubleTapTracker);
  const shownSlots = useRef(new Map<string, McRealImageSlot>());
  const { burstsRef, burst } = useHeartBursts();
  const last = posts.length - 1;

  const paint = useCallback(() => {
    const { slide } = fitRef.current;
    const position = drag.current?.active ? drag.current.position : spring.current.position;
    slidesRef.current.forEach((node, slideIndex) => {
      const look = slideLook(slideIndex - position, slide);
      node.style.transform = `translate3d(0, ${look.y}px, 0) scale(${look.scale})`;
      node.style.setProperty("--mcreal-veil", String(look.veil));
    });
  }, []);

  const tick = useCallback(
    (now: number) => {
      const dt = lastFrame.current ? now - lastFrame.current : 16;
      lastFrame.current = now;
      const next = springStep(spring.current, target.current, dt);
      spring.current = { position: next.position, velocity: next.velocity };
      paint();
      frame.current = next.resting ? null : requestAnimationFrame(tick);
    },
    [paint],
  );

  const animate = useCallback(() => {
    if (frame.current !== null) return;
    lastFrame.current = 0;
    frame.current = requestAnimationFrame(tick);
  }, [tick]);

  const goTo = useCallback(
    (next: number) => {
      const clamped = Math.min(Math.max(next, 0), Math.max(last, 0));
      if (kickReturn.current !== null) window.clearTimeout(kickReturn.current);
      kickReturn.current = null;
      target.current = clamped;
      animate();
      if (clamped !== index) onIndexChange(clamped);
    },
    [animate, index, last, onIndexChange],
  );

  const kick = useCallback(
    (peek: number) => {
      const home = index;
      target.current = home + peek;
      animate();
      if (kickReturn.current !== null) window.clearTimeout(kickReturn.current);
      kickReturn.current = window.setTimeout(() => {
        kickReturn.current = null;
        target.current = home;
        animate();
      }, DESK.KICK_RETURN_MS);
    },
    [animate, index],
  );

  const step = useCallback(
    (delta: number) => {
      const next = index + delta;
      if (next < 0 || next > last) kick(delta > 0 ? DESK.EDGE_BOUNCE : -DESK.EDGE_BOUNCE);
      else goTo(next);
    },
    [goTo, index, kick, last],
  );

  useEffect(() => {
    if (target.current !== index && !drag.current?.active) {
      target.current = index;
      animate();
    }
  }, [animate, index]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.defaultPrevented || (event.target as HTMLElement).closest("input, textarea, select")) return;
      if (event.key === "ArrowDown" || event.key === "ArrowRight") step(1);
      else if (event.key === "ArrowUp" || event.key === "ArrowLeft") step(-1);
      else return;
      event.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [step]);

  useLayoutEffect(() => {
    const area = areaRef.current;
    if (!area) return;
    const measure = () => {
      const next = fitReel(area.clientWidth - RAIL_RESERVE, area.clientHeight);
      fitRef.current = next;
      setFit(next);
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(area);
    return () => observer.disconnect();
  }, []);

  useLayoutEffect(paint);

  useEffect(
    () => () => {
      if (frame.current !== null) cancelAnimationFrame(frame.current);
      if (kickReturn.current !== null) window.clearTimeout(kickReturn.current);
      if (pendingOpen.current !== null) window.clearTimeout(pendingOpen.current);
    },
    [],
  );

  const onWheel = (event: WheelEvent) => {
    if (event.deltaY === 0) return;
    const now = performance.now();
    const fresh = isFreshWheel(now, lastWheel.current);
    lastWheel.current = now;
    if (fresh) step(event.deltaY > 0 ? 1 : -1);
  };

  const onPointerDown = (event: PointerEvent) => {
    if (event.button !== 0) return;
    drag.current = { startY: event.clientY, origin: index, position: spring.current.position, active: false, samples: [] };
  };

  const onPointerMove = (event: PointerEvent) => {
    const current = drag.current;
    if (!current || fitRef.current.slide <= 0) return;
    const travel = (current.startY - event.clientY) / (fitRef.current.slide * (1 + DESK.GAP));
    if (!current.active) {
      if (Math.abs(current.startY - event.clientY) < DESK.DRAG_THRESHOLD) return;
      current.active = true;
      (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
      if (frame.current !== null) cancelAnimationFrame(frame.current);
      frame.current = null;
    }
    current.position = resist(current.origin + travel, last);
    const now = performance.now();
    current.samples.push([now, current.position]);
    while (current.samples.length > 2 && now - current.samples[0][0] > DESK.VELOCITY_WINDOW_MS) current.samples.shift();
    paint();
  };

  const onPointerUp = () => {
    const current = drag.current;
    drag.current = null;
    if (!current?.active) return;
    suppressClick.current = true;
    const [first, latest] = [current.samples[0], current.samples[current.samples.length - 1]];
    const seconds = first && latest ? (latest[0] - first[0]) / 1000 : 0;
    const velocity = seconds > 0 && performance.now() - latest[0] <= DESK.VELOCITY_WINDOW_MS ? (latest[1] - first[1]) / seconds : 0;
    spring.current = { position: current.position, velocity };
    goTo(releaseTarget(current.origin, current.position, velocity, last));
    animate();
  };

  const onSlideClick = (post: McRealPost, slideIndex: number, event: MouseEvent<HTMLDivElement>) => {
    if (suppressClick.current) {
      suppressClick.current = false;
      return;
    }
    if (slideIndex !== index) {
      goTo(slideIndex);
      return;
    }
    if (locked(post)) return;
    const box = reelRef.current?.getBoundingClientRect();
    const x = event.clientX - (box?.left ?? 0);
    const y = event.clientY - (box?.top ?? 0);
    if (taps.tap(event.timeStamp, x, y) === "double") {
      if (pendingOpen.current !== null) window.clearTimeout(pendingOpen.current);
      pendingOpen.current = null;
      burst(x, y);
      onLike(post);
      return;
    }
    if (!(event.target as HTMLElement).closest("[data-mcreal-media]")) return;
    pendingOpen.current = window.setTimeout(() => {
      pendingOpen.current = null;
      onOpenImage(post, shownSlots.current.get(post.id) ?? "primary");
    }, DOUBLE_TAP_MS);
  };

  const onSwap = useCallback((postId: string, shown: McRealImageSlot) => shownSlots.current.set(postId, shown), []);
  const visible = posts.map((post, slideIndex) => ({ post, slideIndex })).filter(({ slideIndex }) => slideIndex >= index - BEHIND && slideIndex <= index + AHEAD);
  const focused = posts[index];

  return (
    <div ref={areaRef} className="relative flex min-h-0 min-w-0 flex-1 items-start justify-center overflow-hidden" onWheel={onWheel}>
      <div className="relative flex gap-3" style={{ height: fit.height }}>
        <div
          ref={reelRef}
          className="group themed-radius relative cursor-grab touch-none select-none overflow-hidden active:cursor-grabbing"
          style={{ width: fit.width, height: fit.height }}
          onPointerDown={onPointerDown}
          onPointerMove={onPointerMove}
          onPointerUp={onPointerUp}
          onPointerCancel={onPointerUp}
        >
          {visible.map(({ post, slideIndex }) => (
            <div
              key={post.id}
              ref={(node) => {
                if (node) slidesRef.current.set(slideIndex, node);
                else slidesRef.current.delete(slideIndex);
              }}
              className="themed-radius absolute left-0 top-0 origin-center overflow-hidden bg-black will-change-transform"
              style={{ width: fit.width, height: fit.slide, zIndex: slideIndex }}
              onClick={(event) => onSlideClick(post, slideIndex, event)}
            >
              <McRealDeskSlide post={post} isOwn={isOwn(post)} locked={locked(post)} active={slideIndex === index} onSwap={onSwap} />
              <div className="mcreal-slide-veil pointer-events-none absolute inset-0 bg-black" />
            </div>
          ))}

          <div className="pointer-events-none absolute right-3 z-[1000] flex flex-col items-center justify-center gap-2" style={{ top: 0, height: fit.slide }}>
            <div className="pointer-events-auto flex flex-col items-center gap-1 rounded-full bg-black/45 p-1 opacity-0 backdrop-blur-md transition-opacity duration-200 group-hover:opacity-100">
              <button
                type="button"
                disabled={index === 0}
                onClick={(event) => {
                  event.stopPropagation();
                  step(-1);
                }}
                className="flex h-8 w-8 items-center justify-center rounded-full text-white/80 transition-colors hover:bg-white/10 hover:text-white disabled:opacity-30"
                aria-label={t("mcreal.previous")}
              >
                <Icon icon="solar:alt-arrow-up-bold" className="h-5 w-5" />
              </button>
              <div className="flex flex-col items-center gap-1.5 py-1">
                {posts.map((post, dot) =>
                  Math.abs(dot - index) <= DOT_REACH ? (
                    <span
                      key={post.id}
                      className={cn("w-1.5 rounded-full bg-white transition-all duration-300", dot === index ? "h-3.5" : "h-1.5 opacity-35")}
                    />
                  ) : null,
                )}
              </div>
              <button
                type="button"
                disabled={index >= last}
                onClick={(event) => {
                  event.stopPropagation();
                  step(1);
                }}
                className="flex h-8 w-8 items-center justify-center rounded-full text-white/80 transition-colors hover:bg-white/10 hover:text-white disabled:opacity-30"
                aria-label={t("mcreal.next")}
              >
                <Icon icon="solar:alt-arrow-down-bold" className="h-5 w-5" />
              </button>
            </div>
          </div>

          <div className="pointer-events-none absolute inset-0 z-[1001]">
            <McRealHeartBursts ref={burstsRef} />
          </div>
        </div>

        {focused && (
          <div className="flex w-[60px] flex-col justify-end" style={{ height: fit.slide }}>
            {rail(focused, fit.slide)}
          </div>
        )}
      </div>
    </div>
  );
}
