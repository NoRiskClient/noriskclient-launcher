import { useEffect } from "react";
import { useLatest } from "./useLatest";
import { useTauriEvent } from "./useTauriEvent";
import { registerDeepLinkHandler } from "../services/deep-link-service";

export function useDeepLinkHandler<T>(event: string, handler: (payload: T) => void) {
  const handlerRef = useLatest(handler);

  useTauriEvent(event, handler);

  useEffect(
    () => registerDeepLinkHandler(event, (payload) => handlerRef.current(payload as T)),
    [event, handlerRef],
  );
}
