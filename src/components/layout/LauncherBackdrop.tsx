import type { CSSProperties } from "react";
import { useThemeStore } from "../../store/useThemeStore";
import { useBackgroundEffectStore } from "../../store/background-effect-store";
import { useSnowEffectStore } from "../../store/snow-effect-store";
import { useLauncherTheme } from "../../hooks/useLauncherTheme";
import { BackgroundEffect } from "../effects/BackgroundEffect";
import CustomMediaBackground from "../effects/CustomMediaBackground";
import { Snowfall } from "../../features/snow-effect/Snowfall";
import { ThemeEffect } from "../effects/ThemeEffect";
import { hexToRgb } from "../../lib/color";

const MAX_BASE_CHANNEL = 30;

export function launcherBaseColor(accentHex: string, alpha = 1): string {
  const { r, g, b } = hexToRgb(accentHex);
  const channel = (value: number) => Math.min(Math.floor(value * 0.1), MAX_BASE_CHANNEL);
  return `rgba(${channel(r)}, ${channel(g)}, ${channel(b)}, ${alpha})`;
}

export function useLauncherSurface(activeTab: string) {
  const accentColor = useThemeStore((s) => s.accentColor);
  const { customMediaUrl, customMediaOnlyOnPlay, customMediaHideEffects } = useBackgroundEffectStore();
  const isCustomMediaVisible = Boolean(customMediaUrl) && (!customMediaOnlyOnPlay || activeTab === "play");
  const shouldShowEffects = !(isCustomMediaVisible && customMediaHideEffects);
  const base = launcherBaseColor(accentColor.value);

  const style: CSSProperties = {
    backgroundColor: base,
    backgroundSize: "cover",
    backgroundPosition: "center",
    backgroundImage: isCustomMediaVisible
      ? `linear-gradient(to bottom right, ${launcherBaseColor(accentColor.value, 0.3)}, rgba(0,0,0,0.5))`
      : `linear-gradient(to bottom right, ${base}, rgba(0,0,0,0.9))`,
  };

  return { style, shouldShowEffects };
}

export function LauncherBackdrop({ activeTab, showEffects }: { activeTab: string; showEffects: boolean }) {
  const isSnowEnabled = useSnowEffectStore((s) => s.isEnabled);
  const { selectedTheme, selectedThemeBackground } = useLauncherTheme();
  const showThemeBackground = !!selectedThemeBackground && activeTab === "play";

  return (
    <>
      <CustomMediaBackground activeTab={activeTab} />
      {showEffects &&
        (showThemeBackground ? (
          <CustomMediaBackground activeTab={activeTab} media={selectedThemeBackground} />
        ) : (
          <BackgroundEffect />
        ))}
      {showEffects && isSnowEnabled && <Snowfall />}
      {showEffects && <ThemeEffect name={selectedTheme?.effect} />}
    </>
  );
}
