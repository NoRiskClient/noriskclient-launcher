import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { isMobile } from "../lib/platform";

const VIDEO_EXTENSIONS = new Set(["mp4", "webm"]);

export const backgroundMediaType = (path: string): "image" | "video" =>
  VIDEO_EXTENSIONS.has(path.split(".").pop()?.toLowerCase() ?? "") ? "video" : "image";

export const keepBackgroundMedia = (picked: string): Promise<string> =>
  isMobile ? invoke<string>("import_background_media", { picked }) : Promise.resolve(picked);

export const backgroundMediaSrc = (stored: string) =>
  convertFileSrc(stored.startsWith("file://") ? decodeURIComponent(stored.slice("file://".length)) : stored);
