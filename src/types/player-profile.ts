import type { ResolvedCosmeticDto } from "../lib/cosmetics/cosmeticRendererAssets";
import type { McRealPost } from "./mcreal";

export interface PlayerMcRealProfile {
  pinned: (McRealPost | null)[];
  recent: McRealPost[];
  memberSince: number | null;
  playTimeMs: number;
  loginStreakDays: number;
  mcrealStreakDays: number;
}

export interface WishlistCard {
  id: string;
  name: string;
  cosmeticType: string | null;
  rarity: string;
  priceCents: number;
  image: string | null;
  pieces: string[];
  shopPath: string | null;
  cosmetics: ResolvedCosmeticDto[];
}
