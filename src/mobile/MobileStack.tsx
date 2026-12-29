import { useEffect, useRef, useState, type CSSProperties, type PointerEvent, type ReactNode } from "react";
import { useLauncherSurface } from "../components/layout/LauncherBackdrop";
import { closesOnRelease, isSwipe, startsEdgeSwipe } from "./stack-gesture";
import { useBackHandler } from "./useBackHandler";

export const STACK_SLIDE_MS = 320;
const VELOCITY_WINDOW_MS = 80;
const BASE_SHIFT = 28;

interface MobileStackProps {
  open: boolean;
  base: ReactNode;
  onClose: () => void;
  children: ReactNode;
  topStyle?: CSSProperties;
}

export function MobileStack({ open, base, onClose, children, topStyle }: MobileStackProps) {
  const { style: surface } = useLauncherSurface("friends");
  const [mounted, setMounted] = useState(open);
  const [entered, setEntered] = useState(open);
  const [pull, setPull] = useState<number | null>(null);
  const width = useRef(1);
  const touchedAt = useRef<number | null>(null);
  const samples = useRef<{ at: number; x: number }[]>([]);
  useBackHandler(open, onClose);

  useEffect(() => {
    if (open) {
      setMounted(true);
      const frame = requestAnimationFrame(() => requestAnimationFrame(() => setEntered(true)));
      return () => cancelAnimationFrame(frame);
    }
    setEntered(false);
    const timer = window.setTimeout(() => setMounted(false), STACK_SLIDE_MS);
    return () => window.clearTimeout(timer);
  }, [open]);

  const onPointerDown = (event: PointerEvent<HTMLDivElement>) => {
    if (!startsEdgeSwipe(event.clientX)) return;
    event.stopPropagation();
    width.current = event.currentTarget.clientWidth || 1;
    touchedAt.current = event.clientX;
  };

  const onPointerMove = (event: PointerEvent<HTMLDivElement>) => {
    if (touchedAt.current === null) return;
    if (pull === null) {
      if (!isSwipe(touchedAt.current, event.clientX)) return;
      event.currentTarget.setPointerCapture(event.pointerId);
    }
    samples.current = [
      ...samples.current.filter((sample) => event.timeStamp - sample.at < VELOCITY_WINDOW_MS),
      { at: event.timeStamp, x: event.clientX },
    ];
    setPull(Math.max(0, event.clientX));
  };

  const onPointerUp = (event: PointerEvent<HTMLDivElement>) => {
    touchedAt.current = null;
    if (pull === null) return;
    const first = samples.current[0];
    const velocity = first && event.timeStamp > first.at ? (event.clientX - first.x) / (event.timeStamp - first.at) : 0;
    samples.current = [];
    setPull(null);
    if (closesOnRelease(pull, velocity, width.current)) onClose();
  };

  const dragging = pull !== null;
  const progress = dragging ? 1 - Math.min(1, pull / width.current) : entered ? 1 : 0;
  const transition = dragging ? "none" : `transform ${STACK_SLIDE_MS}ms cubic-bezier(0.2, 0.9, 0.3, 1), opacity ${STACK_SLIDE_MS}ms ease`;

  return (
    <div className="relative h-full overflow-hidden">
      <div className="absolute inset-0" style={{ transform: `translate3d(${-BASE_SHIFT * progress}%, 0, 0)`, transition }} aria-hidden={mounted}>
        {base}
        <div className="pointer-events-none absolute inset-0 bg-black" style={{ opacity: 0.35 * progress, transition }} />
      </div>

      {mounted && (
        <div
          className="absolute inset-0 flex flex-col shadow-[-12px_0_32px_rgba(0,0,0,0.45)]"
          style={{ ...surface, ...topStyle, transform: `translate3d(${(1 - progress) * 100}%, 0, 0)`, transition }}
          onPointerDown={onPointerDown}
          onPointerMove={onPointerMove}
          onPointerUp={onPointerUp}
          onPointerCancel={onPointerUp}
        >
          {children}
        </div>
      )}
    </div>
  );
}
