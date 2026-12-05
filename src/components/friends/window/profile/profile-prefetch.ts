import { prefetchAsyncResource } from "../../../../hooks/useAsyncResource";
import { fetchPlayerSkinTexture, playerSkinKey } from "../../../../hooks/useActiveSkinTexture";
import { cosmeticCacheKeys } from "../../../../services/cosmetic-cache";
import { getEquippedCosmetics } from "../../../../services/cosmetic-equip-service";
import { getSelectedIcon } from "../../../../services/cosmetic-icon-service";
import { getPlayerMcRealProfile, getWishlist } from "../../../../services/player-profile-service";

export const profileCacheKeys = {
  mcreal: (playerId: string) => `player-mcreal:${playerId}`,
  wishlist: (playerId: string) => `player-wishlist:${playerId}`,
};

export function prefetchPlayerProfile(playerId: string): void {
  prefetchAsyncResource(profileCacheKeys.mcreal(playerId), () => getPlayerMcRealProfile(playerId));
  prefetchAsyncResource(profileCacheKeys.wishlist(playerId), () => getWishlist(playerId));
  prefetchAsyncResource(playerSkinKey(playerId), () => fetchPlayerSkinTexture(playerId));
  prefetchAsyncResource(cosmeticCacheKeys.equippedCosmetics(playerId), () => getEquippedCosmetics(playerId));
  prefetchAsyncResource(cosmeticCacheKeys.selectedIcon(playerId), () => getSelectedIcon(playerId));
}
