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

const SNAPSHOT_CAMERA_HALF = 4.6 * Math.tan((40 * Math.PI) / 360);
const MODEL_PX = 1 / 22;
const SNAPSHOT_BASE_TURN = Math.PI + 0.4;

interface Pose {
  rotation: number;
  x?: number;
  y: number;
  half: number;
}

const HEAD: Pose = { rotation: Math.PI + 0.5, y: 13.5, half: 12.5 };

const POSES: Record<string, Pose> = {
  HAT: HEAD,
  BANDANA: HEAD,
  FACE: { ...HEAD, rotation: Math.PI + 0.25 },
  CAPE: { rotation: 0.3, y: 4, half: 13 },
  WINGS: { rotation: 0.35, y: 4, half: 25 },
  BACK: { rotation: 0.3, y: 5, half: 19 },
  PET: { rotation: Math.PI + 0.55, x: -5, y: 11.5, half: 11 },
  SHIELD: { rotation: Math.PI / 2 + 0.8, x: 1, y: 2, half: 17 },
  SHOES: { rotation: Math.PI + 0.45, y: -10, half: 9.5 },
  SUIT: { rotation: Math.PI + 0.6, y: 4, half: 16 },
  OVERLAY: { rotation: Math.PI + 0.4, y: 4, half: 16 },
  AURA: { rotation: Math.PI + 0.5, y: 4, half: 16 },
  ACCESSORIES: { rotation: Math.PI + 0.5, y: 7, half: 15 },
};

const WHOLE: Pose = { rotation: Math.PI + 0.5, y: 0, half: 20 };

export interface Showcase {
  turn: number;
  zoom: number;
  originX: number;
  originY: number;
}

export function showcaseFor(cosmeticType: string | null, isBundle: boolean): Showcase {
  const pose = isBundle ? WHOLE : (POSES[(cosmeticType ?? "").toUpperCase()] ?? WHOLE);
  return {
    turn: pose.rotation - SNAPSHOT_BASE_TURN,
    zoom: SNAPSHOT_CAMERA_HALF / (pose.half * MODEL_PX),
    originX: 0.5 + ((pose.x ?? 0) * MODEL_PX) / (2 * SNAPSHOT_CAMERA_HALF),
    originY: 0.5 - (pose.y * MODEL_PX) / (2 * SNAPSHOT_CAMERA_HALF),
  };
}
