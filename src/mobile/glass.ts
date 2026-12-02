import type { CSSProperties } from "react";
import { withAlpha } from "../lib/color";

export function glassSurface(accent: string, strength: "subtle" | "solid" | "opaque" = "subtle"): CSSProperties {
  if (strength === "opaque") {
    return {
      backgroundColor: `color-mix(in srgb, ${accent} 12%, rgb(11, 11, 17))`,
      border: `1px solid ${withAlpha(accent, 0.28)}`,
    };
  }
  return strength === "solid"
    ? {
        backgroundColor: `color-mix(in srgb, ${accent} 14%, rgba(14, 14, 20, 0.8))`,
        border: `1px solid ${withAlpha(accent, 0.28)}`,
      }
    : {
        backgroundColor: withAlpha(accent, 0.1),
        border: `1px solid ${withAlpha(accent, 0.22)}`,
      };
}
