import { invalidateAsyncResource } from "../hooks/useAsyncResource";
import { normalizeUuid } from "../lib/uuid";

const EQUIPPED_COSMETICS = "equipped-cosmetics";
const SELECTED_ICON = "selected-icon";
const ACTIVE_SKIN = "active-skin";
const VANILLA_CAPE = "vanilla-cape";


export const cosmeticCacheKeys = {
  equippedCosmetics: (playerId: string) => `${EQUIPPED_COSMETICS}:${normalizeUuid(playerId)}`,
  selectedIcon: (playerId: string) => `${SELECTED_ICON}:${normalizeUuid(playerId)}`,
  activeSkin: (playerId: string) => `${ACTIVE_SKIN}:${normalizeUuid(playerId)}`,
  vanillaCape: (playerId: string) => `${VANILLA_CAPE}:${normalizeUuid(playerId)}`,
};

export function invalidateEquippedCosmetics(): void {
  invalidateAsyncResource(EQUIPPED_COSMETICS);
}

export function invalidateVanillaCape(): void {
  invalidateAsyncResource(VANILLA_CAPE);
}

export function invalidateSelectedIcon(): void {
  invalidateAsyncResource(SELECTED_ICON);
}

export function invalidatePlayerAppearance(): void {
  invalidateEquippedCosmetics();
  invalidateSelectedIcon();
}
