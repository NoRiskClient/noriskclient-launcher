import { Snowfall } from "../../features/snow-effect/Snowfall";
import { useSnowEffectStore } from "../../store/snow-effect-store";

// A theme's effect by name; an unknown one shows nothing
export function ThemeEffect({ name }: { name?: string | null }) {
  const isSnowEnabled = useSnowEffectStore((state) => state.isEnabled);

  switch (name) {
    case "snow":
      // the user's own snow already falls
      return isSnowEnabled ? null : <Snowfall alwaysOn />;
    default:
      return null;
  }
}
