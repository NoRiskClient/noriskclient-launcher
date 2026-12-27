import { useEffect } from "react";
import { listen } from "@tauri-apps/api/event";
import { useLatest } from "./useLatest";

export function useTauriEvent<T>(event: string, handler: (payload: T) => void, enabled = true) {
  const handlerRef = useLatest(handler);

  useEffect(() => {
    if (!enabled) return;
    let active = true;
    const unlisten = listen<T>(event, ({ payload }) => {
      if (active) handlerRef.current(payload);
    });
    return () => {
      active = false;
      void unlisten.then((stop) => stop());
    };
  }, [event, enabled, handlerRef]);
}
