import { useEffect, useRef, useState, type PointerEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { useThemeStore } from "../store/useThemeStore";
import { shouldDismiss } from "../lib/pull-to-dismiss";
import { glassSurface } from "./glass";
import { useBackHandler } from "./useBackHandler";

interface MobileSheetProps {
  title: string;
  onClose: () => void;
  children: ReactNode;
  tall?: boolean;
}

const SLIDE_MS = 340;
const SLIDE_EASE = "cubic-bezier(0.2, 0.9, 0.3, 1)";

export function MobileSheet({ title, onClose, children, tall = false }: MobileSheetProps) {
  const { t } = useTranslation();
  const accent = useThemeStore((s) => s.accentColor.value);
  const sheetRef = useRef<HTMLDivElement>(null);
  const start = useRef<{ y: number; at: number } | null>(null);
  const [pull, setPull] = useState(0);
  const [dragging, setDragging] = useState(false);
  const [shown, setShown] = useState(false);

  useEffect(() => {
    const frame = requestAnimationFrame(() => requestAnimationFrame(() => setShown(true)));
    return () => cancelAnimationFrame(frame);
  }, []);

  const close = () => {
    if (!shown) return;
    setShown(false);
    window.setTimeout(onClose, SLIDE_MS);
  };
  useBackHandler(true, close);

  const onPointerDown = (event: PointerEvent<HTMLDivElement>) => {
    event.currentTarget.setPointerCapture(event.pointerId);
    start.current = { y: event.clientY, at: event.timeStamp };
    setDragging(true);
  };

  const onPointerMove = (event: PointerEvent<HTMLDivElement>) => {
    if (!start.current) return;
    setPull(Math.max(0, event.clientY - start.current.y));
  };

  const onPointerUp = (event: PointerEvent<HTMLDivElement>) => {
    const began = start.current;
    start.current = null;
    setDragging(false);
    if (!began) return;
    const velocity = (event.clientY - began.y) / Math.max(1, event.timeStamp - began.at);
    if (shouldDismiss(pull, velocity, sheetRef.current?.clientHeight ?? window.innerHeight)) close();
    else setPull(0);
  };

  return createPortal(
    <div
      className="fixed inset-x-0 top-0 z-[950] flex flex-col justify-end"
      style={{
        bottom: "var(--keyboard-inset, 0px)",
        backgroundColor: shown ? "rgba(0, 0, 0, 0.55)" : "rgba(0, 0, 0, 0)",
        transition: `bottom var(--keyboard-duration, 250ms) var(--keyboard-ease, ease-out), background-color ${SLIDE_MS}ms ease`,
      }}
      onClick={close}
    >
      <div
        ref={sheetRef}
        className="themed-radius-top flex max-h-[88%] flex-col px-5"
        style={{
          ...glassSurface(accent, "opaque"),
          borderBottom: "none",
          paddingBottom: "calc(env(safe-area-inset-bottom) + 12px)",
          transform: shown ? `translate3d(0, ${pull}px, 0)` : "translate3d(0, 100%, 0)",
          transition: dragging ? "none" : `transform ${SLIDE_MS}ms ${SLIDE_EASE}`,
          willChange: "transform",
          ...(tall ? { height: "80%" } : {}),
        }}
        onClick={(e) => e.stopPropagation()}
      >
        <div
          className="-mx-5 shrink-0 touch-none px-5 pb-3 pt-2"
          onPointerDown={onPointerDown}
          onPointerMove={onPointerMove}
          onPointerUp={onPointerUp}
          onPointerCancel={onPointerUp}
        >
          <div className="mx-auto mb-3 h-1.5 w-10 rounded-full bg-white/25" />
          {tall ? (
            <h2 className="text-center font-minecraft text-base normal-case text-white">{title}</h2>
          ) : (
            <div className="flex items-center justify-between">
              <h2 className="font-minecraft text-xl normal-case text-white">{title}</h2>
              <button type="button" className="text-white/60" onClick={close} aria-label={t("common.close")}>
                <Icon icon="solar:close-circle-bold" className="h-7 w-7" />
              </button>
            </div>
          )}
        </div>
        <div className="min-h-0 flex-1">{children}</div>
      </div>
    </div>,
    document.body,
  );
}
