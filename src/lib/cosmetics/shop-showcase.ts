export const RARITY_COLORS: Record<string, string> = {
  COMMON: "#9aa0ab",
  UNCOMMON: "#5fd38a",
  RARE: "#4f8eff",
  EPIC: "#b07cff",
  LEGENDARY: "#ffb347",
  EXCLUSIVE: "#ff6b8b",
};

export const rarityColor = (rarity: string) => RARITY_COLORS[rarity.toUpperCase()] ?? RARITY_COLORS.COMMON;

export const MANNEQUIN_SKIN = "/skins/shop-mannequin.png";

export interface Showcase {
  turn: number;
  zoom: number;
  focusY: number;
}

const HEAD: Showcase = { turn: 0.5, zoom: 2.3, focusY: 6 };

const SHOWCASES: Record<string, Showcase> = {
  HAT: HEAD,
  BANDANA: HEAD,
  FACE: { turn: 0.25, zoom: 2.3, focusY: 6 },
  CAPE: { turn: 0.3 - Math.PI, zoom: 1.2, focusY: 40 },
  WINGS: { turn: 0.35 - Math.PI, zoom: 1, focusY: 40 },
  BACK: { turn: 0.3 - Math.PI, zoom: 1.25, focusY: 40 },
  SHOES: { turn: 0.45, zoom: 2.2, focusY: 96 },
  SUIT: { turn: 0.6, zoom: 1.15, focusY: 40 },
  OVERLAY: { turn: 0.4, zoom: 1.15, focusY: 40 },
  AURA: { turn: 0.5, zoom: 1.1, focusY: 40 },
};

export const WHOLE_SHOWCASE: Showcase = { turn: 0.5, zoom: 1, focusY: 50 };

export const showcaseFor = (cosmeticType: string | null) => SHOWCASES[(cosmeticType ?? "").toUpperCase()] ?? WHOLE_SHOWCASE;
