import { cosmeticCacheKeys } from "../services/cosmetic-cache";
import { VanillaCapeService } from "../services/vanilla-cape-service";
import { useMinecraftAuthStore } from "../store/minecraft-auth-store";
import type { VanillaCape } from "../types/vanillaCapes";
import { useAsyncResource } from "./useAsyncResource";

export function useActiveVanillaCape(enabled: boolean): VanillaCape | null {
  const accountId = useMinecraftAuthStore((state) => state.activeAccount?.id);
  const ownerId = enabled ? accountId : undefined;

  const { data } = useAsyncResource<VanillaCape | null>(
    ownerId ? () => VanillaCapeService.getCurrentlyEquippedVanillaCape() : null,
    [ownerId],
    null,
    { cacheKey: ownerId ? cosmeticCacheKeys.vanillaCape(ownerId) : undefined },
  );

  return data;
}
