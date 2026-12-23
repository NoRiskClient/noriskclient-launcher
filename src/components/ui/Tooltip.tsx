import React, { useState, useRef, useEffect, useLayoutEffect } from "react";
import { createPortal } from "react-dom";
import { useThemeStore } from "../../store/useThemeStore";

interface TooltipProps {
  content: string | React.ReactNode;
  children: React.ReactNode;
  delay?: number;
  className?: string;
  wrapperClassName?: string;
  // "cursor" (default): follows the mouse. "top"/"bottom": static, centered above/below the trigger.
  position?: "cursor" | "top" | "bottom";
}

function cursorTooltipPosition(
  clientX: number,
  clientY: number,
  tooltipWidth: number,
  tooltipHeight: number,
) {
  let x = clientX + 8;
  let y = clientY + 8;

  if (x + tooltipWidth > window.innerWidth) {
    x = clientX - tooltipWidth - 8;
  }

  if (y + tooltipHeight > window.innerHeight) {
    y = clientY - tooltipHeight - 8;
  }

  return {
    x: Math.max(8, x),
    y: Math.max(8, y),
  };
}

export function Tooltip({
  content,
  children,
  delay = 300,
  className = "",
  wrapperClassName = "",
  position = "cursor",
}: TooltipProps) {
  const isStatic = position === "top" || position === "bottom";
  const isBottom = position === "bottom";
  const [isVisible, setIsVisible] = useState(false);
  const [staticPosition, setStaticPosition] = useState({ x: 0, y: 0 });
  const triggerRef = useRef<HTMLDivElement>(null);
  const tooltipRef = useRef<HTMLDivElement>(null);
  const timeoutRef = useRef<ReturnType<typeof setTimeout>>();
  const isHoveringRef = useRef(false);
  const pointerRef = useRef({ x: 0, y: 0 });
  const tooltipSizeRef = useRef({ width: 200, height: 30 });
  const frameRef = useRef<number | null>(null);

  // Theme values
  const accentColor = useThemeStore((state) => state.accentColor);

  const placeCursorTooltip = () => {
    const tooltip = tooltipRef.current;
    if (!tooltip) return;
    const { x, y } = cursorTooltipPosition(
      pointerRef.current.x,
      pointerRef.current.y,
      tooltipSizeRef.current.width,
      tooltipSizeRef.current.height,
    );
    tooltip.style.transform = `translate3d(${x}px, ${y}px, 0)`;
  };

  const scheduleCursorPosition = () => {
    if (frameRef.current !== null) return;
    frameRef.current = requestAnimationFrame(() => {
      frameRef.current = null;
      placeCursorTooltip();
    });
  };

  // Static mode: anchor centered above/below the trigger. The transform on the tooltip element
  // handles centering + vertical placement, so we only need the center-edge point.
  const positionAboveTrigger = () => {
    const rect = triggerRef.current?.getBoundingClientRect();
    if (!rect) return;
    setStaticPosition({ x: rect.left + rect.width / 2, y: isBottom ? rect.bottom + 8 : rect.top - 8 });
  };

  const showTooltip = (e: React.MouseEvent) => {
    isHoveringRef.current = true;

    if (isStatic) {
      positionAboveTrigger();
    } else {
      pointerRef.current = { x: e.clientX, y: e.clientY };
    }

    timeoutRef.current = setTimeout(() => {
      timeoutRef.current = undefined;
      if (isHoveringRef.current) {
        setIsVisible(true);
      }
    }, delay);
  };

  const handleMouseMove = (e: React.MouseEvent) => {
    if (isStatic) return; // static tooltip doesn't follow the cursor
    if (!isHoveringRef.current) return;

    pointerRef.current = { x: e.clientX, y: e.clientY };

    if (!isVisible) {
      // Wenn der Tooltip noch nicht sichtbar ist, zeige ihn sofort
      if (timeoutRef.current) {
        clearTimeout(timeoutRef.current);
        timeoutRef.current = undefined;
      }
      setIsVisible(true);
    } else {
      // Coalesce mousemove events into one transform update per frame. The tooltip
      // node is moved imperatively so hover motion causes no React re-render and no
      // offsetWidth/offsetHeight layout read per event.
      scheduleCursorPosition();
    }
  };

  const hideTooltip = () => {
    isHoveringRef.current = false;
    if (timeoutRef.current) {
      clearTimeout(timeoutRef.current);
      timeoutRef.current = undefined;
    }
    if (frameRef.current !== null) {
      cancelAnimationFrame(frameRef.current);
      frameRef.current = null;
    }
    setIsVisible(false);
  };

  useEffect(() => {
    return () => {
      if (timeoutRef.current) {
        clearTimeout(timeoutRef.current);
      }
      if (frameRef.current !== null) {
        cancelAnimationFrame(frameRef.current);
      }
    };
  }, []);

  // Cursor mode: measure the mounted tooltip once per content change and position it
  // from the last pointer location. Subsequent mouse moves only update the transform.
  useLayoutEffect(() => {
    if (!isVisible || isStatic) return;
    const tooltip = tooltipRef.current;
    if (!tooltip) return;
    tooltipSizeRef.current = {
      width: tooltip.offsetWidth || 200,
      height: tooltip.offsetHeight || 30,
    };
    placeCursorTooltip();
  }, [isVisible, isStatic, content, className]);

  // Static mode: once the tooltip is measurable, clamp its centered x so it never
  // overflows the viewport edges (e.g. buttons near the right border).
  useLayoutEffect(() => {
    if (!isStatic || !isVisible) return;
    const rect = triggerRef.current?.getBoundingClientRect();
    const tip = tooltipRef.current;
    if (!rect || !tip) return;
    const margin = 8;
    const half = tip.offsetWidth / 2;
    let x = rect.left + rect.width / 2;
    x = Math.min(x, window.innerWidth - margin - half);
    x = Math.max(x, margin + half);
    const y = isBottom ? rect.bottom + 8 : rect.top - 8;
    setStaticPosition((prev) => (prev.x === x && prev.y === y ? prev : { x, y }));
  }, [isVisible, isStatic]);

  const getTooltipClasses = () => {
    // z above modals/overlays (Modal + global modal portal use z-[1000]) so tooltips render on top
    const baseClasses = "fixed z-[1100] px-3 py-2 text-xs font-minecraft text-white border-2 pointer-events-none transition-opacity duration-200 rounded-lg backdrop-blur-md glass-panel";

    return `${baseClasses} ${className}`;
  };

  if (content === null || content === undefined || content === "") return <>{children}</>;

  return (
    <>
      <div
        ref={triggerRef}
        onMouseEnter={showTooltip}
        onMouseMove={handleMouseMove}
        onMouseLeave={hideTooltip}
        // `inline-flex items-center` instead of `inline-block` so the trigger
        // wrapper has the same baseline/alignment semantics as the chips + icon
        // buttons around it in flex rows. Plain `inline-block` was offsetting
        // wrapped children by ~1px because its baseline sits on the last line
        // of text while neighboring `inline-flex` items center their content.
        className={`inline-flex items-center ${wrapperClassName}`}
      >
        {children}
      </div>

      {isVisible && createPortal(
        <div
          ref={tooltipRef}
          className={getTooltipClasses()}
          style={{
            left: isStatic ? staticPosition.x : 0,
            top: isStatic ? staticPosition.y : 0,
            position: 'fixed',
            // static mode: center horizontally on the anchor point and sit above/below it
            transform: isStatic ? (isBottom ? 'translate(-50%, 0)' : 'translate(-50%, -100%)') : undefined,
            willChange: isStatic ? undefined : 'transform',
            textAlign: isStatic ? 'center' : undefined,
            backgroundColor: `${accentColor.value}20`, // Wie ProfileIconV2
            borderColor: `${accentColor.value}60`, // Wie ProfileIconV2
            maxWidth: '300px', // Kompakt für kürzere Texte
            wordWrap: 'break-word', // Automatischer Wortumbruch
          }}
        >
          {content}
        </div>,
        document.body
      )}
    </>
  );
}

// Convenience component for simple tooltip usage
interface SimpleTooltipProps extends Omit<TooltipProps, 'children'> {
  children: React.ReactNode;
}

export function SimpleTooltip(props: SimpleTooltipProps) {
  return <Tooltip {...props} />;
}

// Static tooltip: shown centered above the trigger element instead of following the cursor.
export function StaticTooltip(props: Omit<TooltipProps, 'position'>) {
  return <Tooltip {...props} position="top" />;
}
