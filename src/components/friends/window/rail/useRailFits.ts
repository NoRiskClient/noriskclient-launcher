import { useEffect, useState } from "react";

const RAIL_MIN_WINDOW_WIDTH = 1180;

export function useRailFits(minWidth = RAIL_MIN_WINDOW_WIDTH, minHeight = 0): boolean {
  const fitsNow = () => window.innerWidth >= minWidth && window.innerHeight >= minHeight;
  const [fits, setFits] = useState(fitsNow);
  useEffect(() => {
    const update = () => setFits(fitsNow());
    window.addEventListener("resize", update);
    return () => window.removeEventListener("resize", update);
  }, [minWidth, minHeight]);
  return fits;
}
