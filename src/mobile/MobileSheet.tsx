import { useRef, useState, type PointerEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { useThemeStore } from "../store/useThemeStore";
import { shouldDismiss } from "../lib/pull-to-dismiss";
import { glassSurface } from "./glass";

interface MobileSheetProps {
  title: string;
  onClose: () => void;
  children: ReactNode;
  tall?: boolean;
}


export function MobileSheet({ title, onClose, children, tall = false }: MobileSheetProps) {
  const { t } = useTranslation();
  const accent = useThemeStore((s) => s.accentColor.value);
  const sheetRef = useRef<HTMLDivElement>(null);
  const start = useRef<{ y: number; at: number } | null>(null);
  const [pull, setPull] = useState(0);
  const [dragging, setDragging] = useState(false);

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
    if (shouldDismiss(pull, velocity, sheetRef.current?.clientHeight ?? window.innerHeight)) onClose();
    else setPull(0);
  };

  return createPortal(
    <div className="fixed inset-0 z-[950] flex flex-col justify-end bg-black/55 backdrop-blur-[2px]" onClick={onClose}>
      <div
        ref={sheetRef}
        className="themed-radius-top flex max-h-[88%] flex-col px-5 backdrop-blur-2xl"
        style={{
          ...glassSurface(accent, "solid"),
          borderBottom: "none",
          marginBottom: "var(--keyboard-settled, 0px)",
          paddingBottom: "calc(env(safe-area-inset-bottom) + 12px)",
          transform: `translate3d(0, calc(${pull}px + var(--keyboard-lift, 0px)), 0)`,
          transition: dragging ? "none" : "var(--keyboard-motion, transform 280ms cubic-bezier(0.2, 0.9, 0.3, 1))",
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
              <button type="button" className="text-white/60" onClick={onClose} aria-label={t("common.close")}>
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
