import type { LocalContentItem } from "../types/profile";
import type { UnifiedVersion } from "../types/unified";

export interface VersionChangePlan {
  updates: { mod: LocalContentItem; version: UnifiedVersion }[];
  unsupported: LocalContentItem[];
  unknown: LocalContentItem[];
}

export function modName(mod: LocalContentItem): string {
  return mod.modrinth_info?.name ?? mod.curseforge_info?.name ?? mod.filename;
}

export function planVersionChange(
  mods: LocalContentItem[],
  versionFor: (mod: LocalContentItem) => UnifiedVersion | undefined,
  modrinthAnswered: boolean,
): VersionChangePlan {
  const plan: VersionChangePlan = { updates: [], unsupported: [], unknown: [] };
  for (const mod of mods) {
    const version = versionFor(mod);
    if (version) {
      const installed = mod.modrinth_info?.version_id ?? mod.curseforge_info?.file_id;
      if (version.id !== installed) plan.updates.push({ mod, version });
      continue;
    }
    if (mod.is_disabled) continue;
    const isMissingOnModrinth = modrinthAnswered && !!mod.modrinth_info && mod.curseforge_info?.fingerprint == null;
    (isMissingOnModrinth ? plan.unsupported : plan.unknown).push(mod);
  }
  return plan;
}
