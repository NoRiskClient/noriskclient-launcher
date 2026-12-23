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

    const onPointerDown = (event: PointerEvent) => event.stopImmediatePropagation();

    const onMouseDown = (event: MouseEvent) => {
      swallow(event);
      captured ??= mouseBinding(event.button);
    };

    const onRelease = (event: Event) => {
      swallow(event);
      finish();
    };

    const onBlur = () => (captured ? finish() : latest.current.onCancel());

    const inputListeners = Object.entries({
      keydown: onKeyDown,
      keyup: onRelease,
      pointerdown: onPointerDown,
      mousedown: onMouseDown,
      mouseup: onRelease,
      click: swallow,
      auxclick: swallow,
      contextmenu: swallow,
    });

    for (const [name, listener] of inputListeners) window.addEventListener(name, listener, true);
    window.addEventListener("blur", onBlur);

    return () => {
      clearTimeout(finishTimer);
      for (const [name, listener] of inputListeners) window.removeEventListener(name, listener, true);
      window.removeEventListener("blur", onBlur);
    };
  }, [active, latest]);
}
