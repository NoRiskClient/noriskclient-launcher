import React from "react";
import { useThemeStore } from "../../store/useThemeStore";
import { useWindowFocus } from "../../hooks/useWindowFocus";

const CELL_HEIGHT = 20;

interface RetroGridEffectProps {
  className?: string;
  style?: React.CSSProperties;
  renderMode?: "top" | "bottom" | "both";
  perspective?: string;
  gridBackgroundColor?: string;
  customGridLineColor?: string;
  isAnimationEnabled?: boolean;
}

export function RetroGridEffect({
  className,
  style,
  renderMode = "both",
  perspective = "150px",
  gridBackgroundColor,
  customGridLineColor,
  isAnimationEnabled = true,
}: RetroGridEffectProps) {
  const accentColor = useThemeStore((state) => state.accentColor);
  const isBackgroundAnimationEnabled = useThemeStore((state) => state.isBackgroundAnimationEnabled);
  const isWindowFocused = useWindowFocus();
  const gridLineColor = customGridLineColor || `${accentColor.value}80`;
  
  // Animation should only run if both window is focused AND background animations are enabled (or explicitly enabled)
  const shouldAnimate = isWindowFocused && (isAnimationEnabled && isBackgroundAnimationEnabled);

  let effectiveGridBackgroundColor;
  if (gridBackgroundColor !== undefined) {
    effectiveGridBackgroundColor = gridBackgroundColor;
  } else {
    const r = parseInt(accentColor.value.slice(1, 3), 16);
    const g = parseInt(accentColor.value.slice(3, 5), 16);
    const b = parseInt(accentColor.value.slice(5, 7), 16);
    effectiveGridBackgroundColor = `rgba(${r}, ${g}, ${b}, 0)`;
  }

  const planeStyle: React.CSSProperties = {
    width: "150%",
    height: "60%",
    position: "absolute",
    left: "-25%",
    overflow: "hidden",
    pointerEvents: "none",
  };

  const linesStyle = (moveTo: "up" | "down"): React.CSSProperties => ({
    position: "absolute",
    inset: `0 0 -${CELL_HEIGHT}px 0`,
    backgroundImage: `
      linear-gradient(to right, ${gridLineColor} 1px, transparent 1px),
      linear-gradient(to bottom, ${gridLineColor} 1px, transparent 1px)
    `,
    backgroundSize: `40px ${CELL_HEIGHT}px`,
    animation: shouldAnimate
      ? `retro-grid-move 1s linear infinite${moveTo === "down" ? " reverse" : ""}`
      : "none",
  });

  const fade = (direction: "top" | "bottom"): React.CSSProperties => {
    const image = `linear-gradient(to ${direction}, rgba(0,0,0,1) 10%, rgba(0,0,0,0) 60%)`;
    return { WebkitMaskImage: image, maskImage: image };
  };

  const keyframes = `
    @keyframes retro-grid-move {
      to { transform: translateY(-${CELL_HEIGHT}px); }
    }
  `;

  return (
    <div
      className={className}
      style={{
        position: "absolute",
        inset: 0,
        overflow: "hidden",
        pointerEvents: "none",
        backgroundColor: effectiveGridBackgroundColor,
        perspective: perspective,
        zIndex: 0,
        ...style,
      }}
    >
      <style>{keyframes}</style>
      {(renderMode === "top" || renderMode === "both") && (
        <div style={{ ...planeStyle, ...fade("bottom"), transform: "rotateX(-140deg)", top: "-10%" }}>
          <div style={linesStyle("down")} />
        </div>
      )}
      {(renderMode === "bottom" || renderMode === "both") && (
        <div style={{ ...planeStyle, ...fade("top"), transform: "rotateX(140deg)", bottom: "-10%" }}>
          <div style={linesStyle("up")} />
        </div>
      )}
    </div>
  );
}
