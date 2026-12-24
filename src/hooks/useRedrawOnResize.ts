import { useEffect, type RefObject } from "react";
import { _roots } from "@react-three/fiber";

type Root = NonNullable<ReturnType<typeof _roots.get>>;

const redrawWhenResized = ({ store }: Root) =>
  store.subscribe(({ size, advance }, previous) => {
    if (size !== previous.size) advance(performance.now());
  });

export function useRedrawOnResize(container: RefObject<HTMLElement>) {
  useEffect(() => {
    let watched: Root | undefined;
    let unwatch: (() => void) | undefined;

    const watchCanvas = () => {
      const canvas = container.current?.querySelector("canvas");
      const root = canvas ? _roots.get(canvas) : undefined;
      if (!root || root === watched) return;
      unwatch?.();
      watched = root;
      unwatch = redrawWhenResized(root);
    };

    window.addEventListener("resize", watchCanvas);
    return () => {
      window.removeEventListener("resize", watchCanvas);
      unwatch?.();
    };
  }, [container]);
}
