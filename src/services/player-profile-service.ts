import { invoke } from "@tauri-apps/api/core";
import type { SkinVariant } from "../types/localSkin";
import type { PlayerMcRealProfile, WishlistCard } from "../types/player-profile";

export const getPlayerMcRealProfile = (playerId: string): Promise<PlayerMcRealProfile> =>
  invoke("mcreal_get_profile", { playerId });

export const getWishlist = (playerId: string): Promise<WishlistCard[]> => invoke("get_wishlist", { playerId });

export const getPlayerSkin = (playerId: string): Promise<{ base64: string; variant: SkinVariant }> =>
  invoke("get_player_skin", { playerId });
