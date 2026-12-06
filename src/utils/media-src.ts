import { convertFileSrc, invoke, isTauri } from "@tauri-apps/api/core";

import { isLinux } from "./platform";

let base: string | null = null;

export async function initializeMediaSrc(): Promise<void> {
  if (!isLinux() || !isTauri()) return;
  base = await invoke<string | null>("clip_media_base_url");
}

export function mediaSrc(path: string): string {
  return base ? `${base}&path=${encodeURIComponent(path)}` : convertFileSrc(path);
}
