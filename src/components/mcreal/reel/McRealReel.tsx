import { useCallback, useEffect, useRef, useState, type PointerEvent, type ReactNode } from "react";
import { createDoubleTapTracker, DOUBLE_TAP_MS, isNearSlide, nearestSlide, shouldLoadMore, slidesInMotion, stackLook } from "../../../lib/mcreal-reel";
import type { McRealImageSlot, McRealPost } from "../../../types/mcreal";
import { McRealHeartBursts, useHeartBursts } from "./McRealHeartBursts";
import { McRealSlide, type McRealSlideActions } from "./McRealSlide";

const TAP_MOVE_PX = 10;
const TAP_HOLD_MS = 350;

interface McRealReelProps extends McRealSlideActions {
  posts: McRealPost[];
  isOwn: (post: McRealPost) => boolean;
  locked: (post: McRealPost) => boolean;
  hasMore: boolean;
  loading: boolean;
  resetKey: string;
  startIndex: number;
  onIndexChange: (index: number) => void;
  bottomSpace: string;
  end: ReactNode;
  onLoadMore: () => void;
  onLike: (post: McRealPost) => void;
  onOpenImage: (post: McRealPost, slot: McRealImageSlot) => void;
}

export function McRealReel({
  posts,
  isOwn,
  locked,
  hasMore,
  loading,
  resetKey,
  startIndex,
  onIndexChange,
  bottomSpace,
  end,
  onLoadMore,
  onLike,
  onOpenImage,
  ...actions
}: McRealReelProps) {
  const scrollerRef = useRef<HTMLDivElement>(null);
  const slidesRef = useRef<(HTMLDivElement | null)[]>([]);
  const frame = useRef<number | null>(null);
  const pendingOpen = useRef<number | null>(null);
  const [taps] = useState(createDoubleTapTracker);
  const [index, setIndex] = useState(0);
  const { burstsRef, burst } = useHeartBursts();
  const shownSlots = useRef(new Map<string, McRealImageSlot>());
  const slideCount = posts.length + 1;

  const height = useRef(0);
  const reducedMotion = useRef(false);

  const arrange = useCallback(() => {
    frame.current = null;
    const scroller = scrollerRef.current;
    if (!scroller || height.current <= 0) return;
    const top = scroller.scrollTop;
    setIndex(nearestSlide(top, height.current, slideCount));
    const { from, to } = slidesInMotion(top, height.current, slideCount);
    for (let slideIndex = from; slideIndex <= to; slideIndex += 1) {
      const slide = slidesRef.current[slideIndex];
      if (!slide) continue;
      const look = stackLook((slideIndex * height.current - top) / height.current, reducedMotion.current);
      slide.style.setProperty("--mcreal-scale", String(look.scale));
      slide.style.setProperty("--mcreal-lift", `${look.lift * 100}%`);
      slide.style.setProperty("--mcreal-veil", String(look.veil));
    }
  }, [slideCount]);

  useEffect(() => {
    const scroller = scrollerRef.current;
    if (!scroller) return;
    const motion = window.matchMedia("(prefers-reduced-motion: reduce)");
    const measure = () => {
      height.current = scroller.clientHeight;
      reducedMotion.current = motion.matches;
      arrange();
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(scroller);
    motion.addEventListener("change", measure);
    return () => {
      observer.disconnect();
      motion.removeEventListener("change", measure);
    };
  }, [arrange]);

  const onSwap = useCallback((postId: string, shown: McRealImageSlot) => shownSlots.current.set(postId, shown), []);

  const onScroll = () => {
    if (frame.current === null) frame.current = requestAnimationFrame(arrange);
  };

  const startAt = useRef(startIndex);
  const shownKey = useRef<string | null>(null);

  useEffect(() => {
    const scroller = scrollerRef.current;
    if (!scroller) return;
    const restoring = shownKey.current === null;
    shownKey.current = resetKey;
    scroller.scrollTo({ top: restoring ? startAt.current * scroller.clientHeight : 0 });
  }, [resetKey]);

  useEffect(() => {
    onIndexChange(index);
  }, [index, onIndexChange]);

  useEffect(() => {
    if (shouldLoadMore({ index, count: posts.length, hasMore, loading })) onLoadMore();
  }, [index, posts.length, hasMore, loading, onLoadMore]);

  useEffect(
    () => () => {
      if (frame.current !== null) cancelAnimationFrame(frame.current);
      if (pendingOpen.current !== null) window.clearTimeout(pendingOpen.current);
    },
    [],
  );

  const pressStart = useRef<{ x: number; y: number; at: number } | null>(null);

  const onPress = (event: PointerEvent<HTMLDivElement>) => {
    pressStart.current = { x: event.clientX, y: event.clientY, at: event.timeStamp };
  };

  const onRelease = (post: McRealPost, event: PointerEvent<HTMLDivElement>) => {
    const start = pressStart.current;
    pressStart.current = null;
    if (!start || (event.target as HTMLElement).closest("button")) return;
    const moved = Math.hypot(event.clientX - start.x, event.clientY - start.y);
    if (moved > TAP_MOVE_PX || event.timeStamp - start.at > TAP_HOLD_MS) return;
    onTap(post, event);
  };

  const onTap = (post: McRealPost, event: PointerEvent<HTMLDivElement>) => {
    if (locked(post)) return;
    const scroller = scrollerRef.current;
    if (!scroller) return;
    const box = scroller.getBoundingClientRect();
    const x = event.clientX - box.left;
    const y = event.clientY - box.top;

    if (taps.tap(event.timeStamp, x, y) === "double") {
      if (pendingOpen.current !== null) window.clearTimeout(pendingOpen.current);
      pendingOpen.current = null;
      burst(x, y);
      onLike(post);
      return;
    }

    const onMedia = (event.target as HTMLElement).closest("[data-mcreal-media]");
    if (!onMedia) return;
    pendingOpen.current = window.setTimeout(() => {
      pendingOpen.current = null;
      onOpenImage(post, shownSlots.current.get(post.id) ?? "primary");
    }, DOUBLE_TAP_MS);
  };

  return (
    <div className="relative h-full">
      <div
        ref={scrollerRef}
        onScroll={onScroll}
        className="mcreal-reel relative h-full snap-y snap-mandatory overflow-y-auto overscroll-contain"
      >
        {Array.from({ length: slideCount }, (_, slideIndex) => (
          <div key={slideIndex} aria-hidden className="pointer-events-none absolute left-0 h-full w-px snap-start snap-always" style={{ top: `${slideIndex * 100}%` }} />
        ))}

        {posts.map((post, slideIndex) => (
          <div
            key={post.id}
            ref={(node) => {
              slidesRef.current[slideIndex] = node;
            }}
            className="mcreal-slide sticky top-0 h-full w-full overflow-hidden"
            onPointerDown={onPress}
            onPointerUp={(event) => onRelease(post, event)}
          >
            <div className="mcreal-slide-body absolute inset-0">
              {isNearSlide(slideIndex, index) ? (
                <McRealSlide
                  post={post}
                  isOwn={isOwn(post)}
                  locked={locked(post)}
                  near
                  active={slideIndex === index}
                  bottomSpace={bottomSpace}
                  onSwap={onSwap}
                  {...actions}
                />
              ) : (
                <div className="h-full w-full bg-black" />
              )}
            </div>
            <div className="mcreal-slide-veil pointer-events-none absolute inset-0 bg-black" />
          </div>
        ))}

        <div
          ref={(node) => {
            slidesRef.current[posts.length] = node;
          }}
          className="mcreal-slide sticky top-0 h-full w-full overflow-hidden bg-black"
        >
          <div className="flex h-full items-center justify-center px-8" style={{ paddingBottom: bottomSpace }}>
            {end}
          </div>
        </div>
      </div>

      <McRealHeartBursts ref={burstsRef} />
    </div>
  );
}
