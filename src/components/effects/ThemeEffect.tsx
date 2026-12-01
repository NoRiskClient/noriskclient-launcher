import type { ReactNode } from "react";
import { Snowfall } from "../../features/snow-effect/Snowfall";

// The effects a theme can name. A name not listed here shows nothing.
const THEME_EFFECTS = new Map<string, () => ReactNode>([["snow", () => <Snowfall alwaysOn />]]);

export function ThemeEffect({ name }: { name?: string | null }) {
  const render = name ? THEME_EFFECTS.get(name) : undefined;
  return render ? <>{render()}</> : null;
}
