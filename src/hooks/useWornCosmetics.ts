import { useMemo } from "react";
import type { SnapshotCosmetic } from "@noriskclient/nrc-skin-renderer/snapshot";

import { capeCosmetic } from "../services/cosmetic-equip-service";
import { useMinecraftAuthStore } from "../store/minecraft-auth-store";
import { useActiveVanillaCape } from "./useActiveVanillaCape";
import { useEquippedCosmetics } from "./useEquippedCosmetics";

export function useWornCosmetics(playerId?: string): { cosmetics: SnapshotCosmetic[]; loading: boolean } {
  const activeId = useMinecraftAuthStore((state) => state.activeAccount?.id);
  const { cosmetics: equipped, loading } = useEquippedCosmetics(playerId ?? activeId);
  const vanillaCape = useActiveVanillaCape(!playerId);

  const cosmetics = useMemo(() => {
    const wearsNoriskCape = equipped.some((cosmetic) => cosmetic.type.toUpperCase() === "CAPE");
    const worn =
      vanillaCape && !wearsNoriskCape
        ? [...equipped, capeCosmetic(vanillaCape.id, vanillaCape.url)]
        : equipped;
    return worn.map((cosmetic) => ({ id: cosmetic.cosmeticId, type: cosmetic.type, urls: cosmetic.urls }));
  }, [equipped, vanillaCape]);

  return { cosmetics, loading };
}
