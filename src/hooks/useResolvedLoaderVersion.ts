import { invoke } from "@tauri-apps/api/core";
import type { Profile, ResolvedLoaderVersion } from "../types/profile";
import { useAsyncResource } from "./useAsyncResource";

type LoaderProfile = Pick<
  Profile,
  "id" | "game_version" | "loader" | "loader_version" | "settings" | "selected_norisk_pack_id"
>;

const resolutionKey = (profile: LoaderProfile, refreshKey: unknown): string =>
  `resolved-loader:${JSON.stringify([
    profile.id,
    profile.game_version,
    profile.loader,
    profile.loader_version,
    profile.settings?.use_overwrite_loader_version,
    profile.settings?.overwrite_loader_version,
    profile.settings?.overwrite_loader_versions,
    profile.selected_norisk_pack_id,
    refreshKey,
  ])}`;

export function useResolvedLoaderVersion(
  profile: LoaderProfile | null | undefined,
  refreshKey?: unknown,
): ResolvedLoaderVersion | null {
  const modded = profile?.game_version && profile.loader !== "vanilla" ? profile : null;
  const cacheKey = modded ? resolutionKey(modded, refreshKey) : undefined;

  return useAsyncResource<ResolvedLoaderVersion | null>(
    modded
      ? () =>
          invoke<ResolvedLoaderVersion>("resolve_loader_version", {
            profileId: modded.id,
            minecraftVersion: modded.game_version,
          })
      : null,
    [cacheKey],
    null,
    { cacheKey },
  ).data;
}
