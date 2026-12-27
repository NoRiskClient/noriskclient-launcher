import { useEffect, useRef } from "react";

import { useGlobalModalStore } from "../../../hooks/useGlobalModal";
import { typing } from "../useEditHistory";

const OWN_ARROWS =
  "input, select, [role=slider], [role=separator], [role=menu], [role=menubar], [role=menuitem]";

interface Transport {
  blocked: boolean;
  busy: boolean;
  onFrame: (by: 1 | -1) => void;
  onSecond: (by: 1 | -1) => void;
  onStart: () => void;
  onEnd: () => void;
  onSetEdge: (which: "start" | "end") => void;
  onDuplicate: () => void;
  onMoment: (by: 1 | -1) => void;
}

export function useTransportKeys(transport: Transport) {
  const latest = useRef(transport);
  latest.current = transport;

  useEffect(() => {
    const key = (event: KeyboardEvent) => {
      const now = latest.current;
      if (event.defaultPrevented || event.altKey || now.blocked || typing()) return;
      if (useGlobalModalStore.getState().modals.length > 0) return;
      const letter = event.key.toLowerCase();

      if (event.ctrlKey || event.metaKey) {
        if (letter !== "d" || event.shiftKey) return;
        event.preventDefault();
        if (!now.busy && !event.repeat) now.onDuplicate();
        return;
      }

      if (letter === "i" || letter === "o") {
        if (event.shiftKey || event.repeat || now.busy) return;
        event.preventDefault();
        now.onSetEdge(letter === "i" ? "start" : "end");
        return;
      }

      if (letter === "m") {
        event.preventDefault();
        if (!event.repeat) now.onMoment(event.shiftKey ? -1 : 1);
        return;
      }

      if (event.target instanceof Element && event.target.closest(OWN_ARROWS)) return;
      if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
        event.preventDefault();
        const by = event.key === "ArrowLeft" ? -1 : 1;
        if (event.shiftKey) now.onSecond(by);
        else now.onFrame(by);
      } else if (event.key === "Home") {
        event.preventDefault();
        now.onStart();
      } else if (event.key === "End") {
        event.preventDefault();
        now.onEnd();
      }
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, []);
}
