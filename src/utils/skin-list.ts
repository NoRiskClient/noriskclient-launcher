import type { MinecraftSkin } from "../types/localSkin";

export function skinsMissingFrom(known: MinecraftSkin[], skins: MinecraftSkin[]): MinecraftSkin[] {
  return skins.filter(
    (skin) => !known.some((other) => other.variant === skin.variant && other.base64_data === skin.base64_data),
  );
}
