import { BACKGROUND_EFFECTS, useBackgroundEffectStore } from "../../store/background-effect-store";
import { useQualitySettingsStore } from "../../store/quality-settings-store";
import { useThemeStore } from "../../store/useThemeStore";
import { MatrixRainEffect } from "./MatrixRainEffect";
import { EnchantmentParticlesEffect } from "./EnchantmentParticlesEffect";
import { NebulaWaves } from "./NebulaWaves";
import { NebulaParticles } from "./NebulaParticles";
import { NebulaGrid } from "./NebulaGrid";
import { NebulaVoxels } from "./NebulaVoxels";
import { NebulaLightning } from "./NebulaLightning";
import { NebulaLiquidChrome } from "./NebulaLiquidChrome";
import PlainBackground from "./PlainBackground";

export function BackgroundEffect() {
  const currentEffect = useBackgroundEffectStore((s) => s.currentEffect);
  const qualityLevel = useQualitySettingsStore((s) => s.qualityLevel);
  const themeAccentColor = useThemeStore((s) => s.accentColor);

  const getQualityParams = () => {
    switch (qualityLevel) {
      case "low":
        return { particleCount: 30, opacity: 0.2, speed: 0.5 };
      case "high":
        return { particleCount: 80, opacity: 0.4, speed: 1.5 };
      default:
        return { particleCount: 50, opacity: 0.3, speed: 1 };
    }
  };

  const qualityParams = getQualityParams();

  switch (currentEffect) {
    case BACKGROUND_EFFECTS.MATRIX_RAIN:
      return (
        <MatrixRainEffect
          speed={qualityParams.speed}
          opacity={qualityParams.opacity}
          forceEnable={false}
        />
      );
    case BACKGROUND_EFFECTS.ENCHANTMENT_PARTICLES:
      return (
        <EnchantmentParticlesEffect
          opacity={qualityParams.opacity}
          particleCount={qualityParams.particleCount}
          speed={qualityParams.speed}
          forceEnable={false}
        />
      );
    case BACKGROUND_EFFECTS.NEBULA_WAVES:
      return (
        <NebulaWaves
          opacity={qualityParams.opacity}
          speed={qualityParams.speed}
        />
      );
    case BACKGROUND_EFFECTS.NEBULA_PARTICLES:
      return (
        <NebulaParticles
          opacity={qualityParams.opacity}
          particleCount={qualityParams.particleCount}
          speed={qualityParams.speed}
        />
      );
    case BACKGROUND_EFFECTS.NEBULA_GRID:
      return (
        <NebulaGrid
          opacity={qualityParams.opacity}
          speed={qualityParams.speed}
          gridSize={30}
        />
      );
    case BACKGROUND_EFFECTS.NEBULA_VOXELS:
      return (
        <NebulaVoxels
          opacity={qualityParams.opacity}
          cubeCount={qualityParams.particleCount}
          speed={qualityParams.speed}
        />
      );
    case BACKGROUND_EFFECTS.NEBULA_LIGHTNING:
      return (
        <NebulaLightning
          opacity={qualityParams.opacity * 2}
          speed={qualityParams.speed}
          intensity={qualityParams.speed * 1.2}
          size={1.5}
        />
      );
    case BACKGROUND_EFFECTS.NEBULA_LIQUID_CHROME:
      return (
        <NebulaLiquidChrome
          opacity={qualityParams.opacity * 2}
          speed={qualityParams.speed * 0.2}
          amplitude={0.5}
          frequencyX={3}
          frequencyY={2}
        />
      );
    case BACKGROUND_EFFECTS.RETRO_GRID:
      const hexToRgbaWithLowOpacity = (hex: string) => {
        const r = parseInt(hex.slice(1, 3), 16);
        const g = parseInt(hex.slice(3, 5), 16);
        const b = parseInt(hex.slice(5, 7), 16);
        return `rgba(${r}, ${g}, ${b}, 0.05)`;
      };
      return (
        <div 
          className="absolute inset-0"
          style={{ backgroundColor: hexToRgbaWithLowOpacity(themeAccentColor.value) }}
        ></div>
      );
    case BACKGROUND_EFFECTS.PLAIN_BACKGROUND:
      return <PlainBackground accentColorValue={themeAccentColor.value} />;
    default:
      return (
        <div className="absolute inset-0 bg-red-500/20">
          Unknown effect: {currentEffect}
        </div>
      );
  }
}
