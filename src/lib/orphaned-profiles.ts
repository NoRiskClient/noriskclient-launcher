import type { ModLoader } from "../types/profile";

export interface OrphanedProfile {
  folder: string;
  name: string;
  gameVersion: string | null;
  loader: ModLoader | null;
  lastPlayed: string | null;
}

export interface OrphanedProfileChoice {
  selected: boolean;
  gameVersion?: string;
  loader?: ModLoader;
}

export interface OrphanedProfileRestore {
  folder: string;
  gameVersion: string;
  loader: ModLoader;
}

export function parseIgnoredFolders(raw: string | null): string[] {
  const folders: unknown = JSON.parse(raw ?? "[]");
  return Array.isArray(folders) ? folders.filter((folder) => typeof folder === "string") : [];
}

export function planRestore(
  orphan: OrphanedProfile,
  choice: OrphanedProfileChoice | undefined,
  knownVersions: string[],
): { gameVersion: string | null; loader: ModLoader | null; restore: OrphanedProfileRestore | null } {
  const isUsable = knownVersions.length === 0 || (orphan.gameVersion !== null && knownVersions.includes(orphan.gameVersion));
  const gameVersion = choice?.gameVersion ?? (isUsable ? orphan.gameVersion : null);
  const loader = choice?.loader ?? orphan.loader;
  const restore = gameVersion && loader ? { folder: orphan.folder, gameVersion, loader } : null;
  return { gameVersion, loader, restore };
}
