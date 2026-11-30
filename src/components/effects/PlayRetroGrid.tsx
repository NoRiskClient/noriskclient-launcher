import type { CSSProperties } from "react";
import { RetroGridEffect } from "./RetroGridEffect";
import { BACKGROUND_EFFECTS, useBackgroundEffectStore } from "../../store/background-effect-store";
import { useThemeStore } from "../../store/useThemeStore";
import { useLauncherTheme } from "../../hooks/useLauncherTheme";

export function PlayRetroGrid({ className, style }: { className?: string; style?: CSSProperties }) {
  const { staticBackground, accentColor } = useThemeStore();
  const { currentEffect, customMediaUrl, customMediaHideEffects } = useBackgroundEffectStore();
  const { isThemeActive, selectedTheme } = useLauncherTheme();
  const effectsHidden = Boolean(customMediaUrl && customMediaHideEffects);
  const themeImageShown = isThemeActive && !!selectedTheme?.backgroundImage;

  if (currentEffect !== BACKGROUND_EFFECTS.RETRO_GRID || effectsHidden || themeImageShown) return null;

  return (
    <div className={className} style={style}>
      <RetroGridEffect
        renderMode="both"
        isAnimationEnabled={!staticBackground}
        customGridLineColor={`${accentColor.value}80`}
      />
    </div>
  );
}
