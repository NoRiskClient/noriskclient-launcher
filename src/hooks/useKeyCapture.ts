import { useEffect } from "react";

import { useKeyboardLayoutStore } from "../store/keyboard-layout-store";
import { keyboardBinding, mouseBinding } from "../utils/keybinds";
import { isWindows } from "../utils/platform";
import { useLatest } from "./useLatest";

interface KeyCaptureHandlers {
  onCapture: (binding: string) => void;
  onUnknownKey: () => void;
  onCancel: () => void;
}

const SWALLOWED_EVENTS = ["click", "auxclick", "contextmenu"];

function swallow(event: Event) {
  event.preventDefault();
  event.stopImmediatePropagation();
}

export function useKeyCapture(active: boolean, handlers: KeyCaptureHandlers) {
  const latest = useLatest(handlers);

  useEffect(() => {
    if (!active) return;
    let captured: string | null = null;
    let finishTimer: ReturnType<typeof setTimeout> | undefined;

    const finish = () => {
      if (!captured) return;
      const binding = captured;
      clearTimeout(finishTimer);
      finishTimer = setTimeout(() => latest.current.onCapture(binding), 0);
    };

    const onKeyDown = (event: KeyboardEvent) => {
      swallow(event);
      if (event.repeat) return;
      if (event.code === "Escape") {
        latest.current.onCancel();
        return;
      }
      if (captured && event.code !== "AltRight") return;
      captured = keyboardBinding(event.code, isWindows());
      if (!captured) {
        latest.current.onUnknownKey();
        return;
      }
      if (!event.shiftKey && !event.ctrlKey && !event.altKey && !event.metaKey) {
        useKeyboardLayoutStore.getState().learn([[event.code, event.key]]);
      }
    };

    const onKeyUp = (event: KeyboardEvent) => {
      swallow(event);
      finish();
    };

    const onPointerDown = (event: PointerEvent) => event.stopImmediatePropagation();

    const onMouseDown = (event: MouseEvent) => {
      swallow(event);
      captured ??= mouseBinding(event.button);
    };

    const onMouseUp = (event: MouseEvent) => {
      swallow(event);
      finish();
    };

    const onBlur = () => (captured ? finish() : latest.current.onCancel());

    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("keyup", onKeyUp, true);
    window.addEventListener("pointerdown", onPointerDown, true);
    window.addEventListener("mousedown", onMouseDown, true);
    window.addEventListener("mouseup", onMouseUp, true);
    window.addEventListener("blur", onBlur);
    for (const name of SWALLOWED_EVENTS) window.addEventListener(name, swallow, true);

    return () => {
      clearTimeout(finishTimer);
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("keyup", onKeyUp, true);
      window.removeEventListener("pointerdown", onPointerDown, true);
      window.removeEventListener("mousedown", onMouseDown, true);
      window.removeEventListener("mouseup", onMouseUp, true);
      window.removeEventListener("blur", onBlur);
      for (const name of SWALLOWED_EVENTS) window.removeEventListener(name, swallow, true);
    };
  }, [active, latest]);
}
