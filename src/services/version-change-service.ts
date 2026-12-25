import { planVersionChange, type VersionChangePlan } from "../lib/version-change-plan";
import { ContentType } from "../types/content";
import type { LocalContentItem, Profile } from "../types/profile";
import { ModPlatform, type InstalledFileInfo } from "../types/unified";
import { versionLoadersForContent } from "../utils/mod-install";
import { getContentPlatform, getInstalledCurseForgeFile, getUpdateIdentifier } from "../utils/update-identifier-utils";
import { toggleContentsFromProfile } from "./content-service";
import { getLocalContent } from "./profile-service";
import UnifiedService from "./unified-service";

export async function loadVersionChangePlan(profile: Profile, gameVersion: string): Promise<VersionChangePlan> {
  const content = await getLocalContent({
    profile_id: profile.id,
    content_type: ContentType.Mod,
    calculate_hashes: true,
    fetch_modrinth_data: true,
    cache_behaviour: "stale_while_revalidate",
  });
  const mods = content.filter((mod) => !mod.is_disabled);
  if (mods.length === 0) return planVersionChange([], () => undefined, true);

  const platforms: Record<string, ModPlatform> = {};
  const fingerprints: Record<string, number> = {};
  const installedFiles: Record<string, InstalledFileInfo> = {};
  for (const mod of mods) {
    const identifier = getUpdateIdentifier(mod);
    if (!identifier) continue;
    platforms[identifier] = getContentPlatform(mod) === "CurseForge" ? ModPlatform.CurseForge : ModPlatform.Modrinth;
    if (mod.curseforge_info?.fingerprint != null) fingerprints[identifier] = mod.curseforge_info.fingerprint;
    const installedFile = getInstalledCurseForgeFile(mod);
    if (installedFile) installedFiles[identifier] = installedFile;
  }

  const { updates, failed_platforms = [] } = await UnifiedService.checkModUpdates(
    {
      hashes: Object.keys(platforms),
      algorithm: "sha1",
      loaders: versionLoadersForContent("Mod", profile.loader) ?? [],
      game_versions: [gameVersion],
      hash_platforms: platforms,
      hash_fingerprints: fingerprints,
      hash_installed_info: installedFiles,
    },
    "stale_while_revalidate",
  );

  return planVersionChange(
    mods,
    (mod) => updates[getUpdateIdentifier(mod) ?? ""],
    !failed_platforms.includes(ModPlatform.Modrinth),
  );
}

export async function updateMods(profileId: string, updates: VersionChangePlan["updates"]): Promise<number> {
  if (updates.length === 0) return 0;
  const { failed } = await UnifiedService.switchContentVersions(
    updates.map(({ mod, version }) =>
      UnifiedService.buildSwitchContentVersionPayload(profileId, ContentType.Mod, mod, version),
    ),
  );
  return failed.length;
}

export async function disableMods(profileId: string, mods: LocalContentItem[]): Promise<number> {
  if (mods.length === 0) return 0;
  const { failed } = await toggleContentsFromProfile(
    mods.map((mod) => ({
      profile_id: profileId,
      enabled: false,
      content_type: ContentType.Mod,
      mod_id: mod.id ?? undefined,
      sha1_hash: mod.sha1_hash ?? undefined,
      file_path: mod.source_type === "custom" ? mod.path_str : undefined,
    })),
  );
  return failed;
}
