import { useMemo, type CSSProperties } from "react";
import { isMobile } from "../../lib/platform";
import { useWindowFocus } from "../../hooks/useWindowFocus";
import { useQualitySettingsStore } from "../../store/quality-settings-store";
import { useSnowEffectStore } from "../../store/snow-effect-store";
import { paintsOnCpu } from "../../utils/platform";
import { createSnowflakes, snowflakeCount } from "./snowflakes";
import "./snowfall.css";

interface SnowfallProps {
  className?: string;
  alwaysOn?: boolean;
}

const FLAKE_IMAGE = `url("data:image/svg+xml,${encodeURIComponent(
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="-4 -4 40 40"><defs><filter id="g"><feGaussianBlur stdDeviation="1.2"/></filter></defs><g stroke="white" stroke-linecap="round" fill="none"><g filter="url(#g)" opacity="0.6" stroke-width="2.5"><path d="M16 4v24M6 9.5l20 13M6 22.5l20-13"/></g><path stroke-width="1.5" d="M16 4v24M6 9.5l20 13M6 22.5l20-13"/><path d="M16 8l-3 3M16 8l3 3M16 24l-3-3M16 24l3-3M10 12l2-3M10 12l-2 2M22 20l2-2M22 20l-2 3M10 20l-2-2M10 20l2 3M22 12l-2-3M22 12l2 2"/><circle cx="16" cy="16" r="2.5"/></g></svg>`,
)}")`;

export function Snowfall({ className = "", alwaysOn = false }: SnowfallProps) {
  const isEnabled = useSnowEffectStore((s) => s.isEnabled);
  const qualityLevel = useQualitySettingsStore((s) => s.qualityLevel);

  const animationPlayState = useWindowFocus() ? "running" : "paused";

  const flakes = useMemo(() => createSnowflakes(snowflakeCount(qualityLevel, isMobile), Math.random), [qualityLevel]);

  if ((!isEnabled && !alwaysOn) || paintsOnCpu()) return null;

  return (
    <div className={`snowfall pointer-events-none fixed inset-0 z-50 overflow-hidden ${className}`} aria-hidden>
      {flakes.map((flake, index) => (
        <span
          key={index}
          className="snowfall-lane"
          style={{ left: `${flake.x}%`, animationDuration: `${flake.swayDuration}s`, animationPlayState } as CSSProperties}
        >
          <span
            className="snowfall-flake"
            style={{
              width: flake.size,
              height: flake.size,
              opacity: flake.opacity,
              backgroundImage: FLAKE_IMAGE,
              animationDuration: `${flake.duration}s`,
              animationDelay: `${flake.delay}s`,
              animationPlayState,
            }}
          />
        </span>
      ))}
    </div>
  );
}
