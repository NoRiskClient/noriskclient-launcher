import { forwardRef, useCallback, useImperativeHandle, useRef, useState, type CSSProperties } from "react";
import { Icon } from "@iconify/react";
import { heartSparks } from "../../../lib/mcreal-reel";

interface McRealBurst {
  id: number;
  x: number;
  y: number;
}

export interface HeartBurstsHandle {
  burst: (x: number, y: number) => void;
}

const SPARKS = heartSparks(8, 70);
const BURST_MS = 900;

export function useHeartBursts() {
  const burstsRef = useRef<HeartBurstsHandle>(null);
  const burst = useCallback((x: number, y: number) => burstsRef.current?.burst(x, y), []);
  return { burstsRef, burst };
}

export const McRealHeartBursts = forwardRef<HeartBurstsHandle>(function McRealHeartBursts(_, ref) {
  const [bursts, setBursts] = useState<McRealBurst[]>([]);

  useImperativeHandle(ref, () => ({
    burst: (x, y) => {
      if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) return;
      const next = { id: performance.now(), x, y };
      setBursts((all) => [...all, next]);
      window.setTimeout(() => setBursts((all) => all.filter((b) => b.id !== next.id)), BURST_MS);
    },
  }));

  return (
    <>
      {bursts.map((burst) => (
        <span key={burst.id} className="mcreal-burst pointer-events-none absolute z-20" style={{ left: burst.x, top: burst.y }}>
          {SPARKS.map((spark, index) => (
            <span
              key={index}
              className="mcreal-spark absolute"
              style={{ "--dx": `${spark.dx}px`, "--dy": `${spark.dy}px` } as CSSProperties}
            >
              <Icon icon="solar:heart-bold" className="h-3.5 w-3.5 text-red-500" />
            </span>
          ))}
          <span className="mcreal-burst-heart absolute">
            <Icon icon="solar:heart-bold" className="h-24 w-24 text-red-500" />
          </span>
        </span>
      ))}
    </>
  );
});
