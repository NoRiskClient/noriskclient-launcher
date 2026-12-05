import { Snowfall } from "../../features/snow-effect/Snowfall";
import { useSnowEffectStore } from "../../store/snow-effect-store";

export function ThemeEffect({ name }: { name?: string | null }) {
  const isSnowEnabled = useSnowEffectStore((state) => state.isEnabled);

  switch (name) {
    case "snow":
      return isSnowEnabled ? null : <Snowfall alwaysOn />;
    default:
      return null;
  }
}
