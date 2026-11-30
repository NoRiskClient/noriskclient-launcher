import { useCallback, useState, type CSSProperties } from "react";
import { Icon } from "@iconify/react";
import { heartSparks } from "../../../lib/mcreal-reel";

export interface McRealBurst {
  id: number;
  x: number;
  y: number;
}

const SPARKS = heartSparks(8, 70);
const BURST_MS = 900;

export function useHeartBursts() {
  const [bursts, setBursts] = useState<McRealBurst[]>([]);
  const burst = useCallback((x: number, y: number) => {
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    const next = { id: performance.now(), x, y };
    setBursts((all) => [...all, next]);
    window.setTimeout(() => setBursts((all) => all.filter((b) => b.id !== next.id)), BURST_MS);
  }, []);
  return { bursts, burst };
}

export function McRealHeartBursts({ bursts }: { bursts: McRealBurst[] }) {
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
            <Icon icon="solar:heart-bold" className="h-24 w-24 text-red-500 drop-shadow-[0_6px_18px_rgba(0,0,0,0.35)]" />
          </span>
        </span>
      ))}
    </>
  );
}
