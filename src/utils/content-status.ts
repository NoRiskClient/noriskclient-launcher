import type { Profile } from '../types/profile';
import type { UnifiedVersion } from '../types/unified';
import type { ContentInstallStatus } from '../types/profile';
import { DATAPACK_LOADER } from './mod-install';

const MOD_LOADERS: string[] = ['fabric', 'forge', 'neoforge', 'quilt'];

const isBuiltForAnotherLoader = (profile: Profile, version: UnifiedVersion): boolean => {
  const modLoaders = version.loaders.map((l) => l.toLowerCase()).filter((l) => MOD_LOADERS.includes(l));
  const usable: string[] = profile.loader === 'quilt' ? ['quilt', 'fabric'] : [profile.loader];
  return modLoaders.length > 0 && !modLoaders.some((l) => usable.includes(l));
};

export const statusForNewInstall = (
  previous?: ContentInstallStatus | null,
): ContentInstallStatus => ({
  is_installed: true,
  is_included_in_norisk_pack: previous?.is_included_in_norisk_pack || false,
  is_specific_version_in_pack: previous?.is_specific_version_in_pack || false,
  is_enabled: true,
  found_item_details: previous?.found_item_details || null,
  norisk_pack_item_details: previous?.norisk_pack_item_details || null,
});

export const findBestVersionForProfile = (
  profile: Profile,
  versions: UnifiedVersion[],
): UnifiedVersion | null => {
  if (!profile || !versions?.length) return null;

  for (const loader of [profile.loader, DATAPACK_LOADER]) {
    const match = versions.find(
      (v) =>
        v.game_versions.includes(profile.game_version) &&
        v.loaders.some((l) => l.toLowerCase() === loader?.toLowerCase()),
    );
    if (match) return match;
  }

  if (profile.game_version) {
    const byGameVersion = versions.find((v) => v.game_versions.includes(profile.game_version));
    if (byGameVersion) return byGameVersion;
  }

  return versions.find((v) => !isBuiltForAnotherLoader(profile, v)) ?? null;
};
