import { useEffect } from "react";

const KEYBOARD_EASE = "cubic-bezier(0.38, 0.7, 0.125, 1)";
const FALLBACK_DURATION_MS = 250;

interface KeyboardEventDetail {
  inset: number;
  duration: number;
}

function setVars(vars: Record<string, string>) {
  const style = document.documentElement.style;
  for (const [name, value] of Object.entries(vars)) style.setProperty(name, value);
}

const applyStartingPoint = () => void document.documentElement.offsetHeight;

export function useKeyboardMotion(enabled: boolean) {
  useEffect(() => {
    if (!enabled) return;
    let settled = 0;
    let settleTimer: number | null = null;

    const onKeyboard = (event: Event) => {
      const { inset, duration } = (event as CustomEvent<KeyboardEventDetail>).detail;
      const ms = duration || FALLBACK_DURATION_MS;
      const motion = `transform ${ms}ms ${KEYBOARD_EASE}`;
      if (settleTimer !== null) window.clearTimeout(settleTimer);
      settleTimer = null;
      setVars({ "--keyboard-inset": `${inset}px`, "--keyboard-duration": `${ms}ms`, "--keyboard-ease": KEYBOARD_EASE });

      const delta = inset - settled;
      if (delta === 0) return;

      if (delta > 0) {
        setVars({ "--keyboard-motion": "none", "--keyboard-lift": "0px" });
        applyStartingPoint();
        setVars({ "--keyboard-motion": motion, "--keyboard-lift": `${-delta}px` });
        settleTimer = window.setTimeout(() => {
          settleTimer = null;
          settled = inset;
          setVars({ "--keyboard-motion": "none", "--keyboard-settled": `${inset}px`, "--keyboard-lift": "0px" });
        }, ms);
        return;
      }

      settled = inset;
      setVars({ "--keyboard-motion": "none", "--keyboard-settled": `${inset}px`, "--keyboard-lift": `${delta}px` });
      applyStartingPoint();
      setVars({ "--keyboard-motion": motion, "--keyboard-lift": "0px" });
    };

    window.addEventListener("nrc-keyboard", onKeyboard);
    return () => {
      if (settleTimer !== null) window.clearTimeout(settleTimer);
      window.removeEventListener("nrc-keyboard", onKeyboard);
    };
  }, [enabled]);
}
