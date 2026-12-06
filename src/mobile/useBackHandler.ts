import { useEffect, useRef, useSyncExternalStore } from "react";
import { onBackButtonPress } from "@tauri-apps/api/app";
import { createBackStack } from "./back-stack";

const backStack = createBackStack();

export function useBackHandler(active: boolean, handle: () => void) {
  const latest = useRef(handle);
  latest.current = handle;
  useEffect(() => {
    if (!active) return;
    return backStack.push(() => latest.current());
  }, [active]);
}

export function useSystemBackButton() {
  const hasLayers = useSyncExternalStore(backStack.subscribe, backStack.hasLayers);
  useEffect(() => {
    if (!hasLayers) return;
    const listener = onBackButtonPress(() => backStack.back());
    return () => void listener.then((l) => l.unregister());
  }, [hasLayers]);
}
