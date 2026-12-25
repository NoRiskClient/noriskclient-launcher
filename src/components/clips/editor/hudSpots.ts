import { MIN_BOX, clamp, tidy } from "./shared.ts";

export type HudSpot = "chat" | "coordinates" | "scoreboard";

export interface Box {
  left: number;
  top: number;
  width: number;
  height: number;
}

export const HUD_SPOTS: { spot: HudSpot; icon: string; label: string }[] = [
  { spot: "chat", icon: "solar:chat-round-line-bold", label: "clips.editor.hud.chat" },
  { spot: "coordinates", icon: "solar:map-point-bold", label: "clips.editor.hud.coordinates" },
  { spot: "scoreboard", icon: "solar:ranking-bold", label: "clips.editor.hud.scoreboard" },
];

export const GUI_SCALES: (number | null)[] = [null, 2, 3, 4];

const SMALLEST_GUI = { width: 320, height: 240 };

const FALLBACK_HEIGHT = 1080;

export function guiScale(choice: number | null, width: number, height: number): number {
  let scale = 1;
  while (
    scale !== choice &&
    Math.floor(width / (scale + 1)) >= SMALLEST_GUI.width &&
    Math.floor(height / (scale + 1)) >= SMALLEST_GUI.height
  ) {
    scale++;
  }
  return scale;
}

function inGui(spot: HudSpot, width: number, height: number): { x: number; y: number; right: number; bottom: number } {
  switch (spot) {
    case "chat":
      return { x: 0, y: height - 140, right: 332, bottom: height - 39 };
    case "coordinates":
      return { x: 0, y: 0, right: 260, bottom: 160 };
    case "scoreboard":
      return { x: width - 145, y: height / 2 - 102, right: width, bottom: height / 2 + 48 };
  }
}

export function hudBox(spot: HudSpot, choice: number | null, ratio: number, pictureHeight: number): Box {
  const height = pictureHeight > 0 ? pictureHeight : FALLBACK_HEIGHT;
  const width = height * ratio;
  const scale = guiScale(choice, width, height);
  const gui = { width: width / scale, height: height / scale };
  const area = inGui(spot, gui.width, gui.height);
  const left = tidy(clamp(area.x / gui.width, 0, 1 - MIN_BOX));
  const top = tidy(clamp(area.y / gui.height, 0, 1 - MIN_BOX));
  return {
    left,
    top,
    width: tidy(clamp(area.right / gui.width - left, MIN_BOX, 1 - left)),
    height: tidy(clamp(area.bottom / gui.height - top, MIN_BOX, 1 - top)),
  };
}
