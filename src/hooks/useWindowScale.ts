import { useEffect, useState } from "react";

const BASE_WIDTH = 1280;
const BASE_HEIGHT = 800;
const STEP = 0.05;

function measure(max: number) {
  const fit = Math.min(window.innerWidth / BASE_WIDTH, window.innerHeight / BASE_HEIGHT);
  return Math.min(max, Math.max(1, Math.floor(fit / STEP) * STEP));
}

export function useWindowScale(max: number) {
  const [scale, setScale] = useState(() => measure(max));

  useEffect(() => {
    const update = () => setScale(measure(max));
    update();
    window.addEventListener("resize", update);
    return () => window.removeEventListener("resize", update);
  }, [max]);

  return scale;
}
