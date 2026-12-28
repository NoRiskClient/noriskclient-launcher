const FEATURED_MODS = ["sodium", "iris", "lithium", "immediatelyfast", "entityculling", "3d skin layers", "mod menu"];
const LIBRARY_MARKERS = ["fabric api", "fabric language", "cloth config", "api", "lib"];
const OWN_MODULE_PREFIX = "nrc-";
const OWN_MODULE_ICON = "/nrc-mod.png";

function isOwnModule(name: string): boolean {
  return name.toLowerCase().startsWith(OWN_MODULE_PREFIX);
}

export function ownModuleIcon(id: string): string | null {
  return isOwnModule(id) ? OWN_MODULE_ICON : null;
}

function previewRank(name: string): number {
  if (isOwnModule(name)) return 1000;
  const lower = name.toLowerCase();
  const featured = FEATURED_MODS.findIndex((mod) => lower.startsWith(mod));
  if (featured >= 0) return featured;
  if (LIBRARY_MARKERS.some((marker) => lower.includes(marker))) return 500;
  return 100;
}

export function sortByPreviewRank<T>(items: readonly T[], nameOf: (item: T) => string): T[] {
  return items
    .map((item, index) => ({ item, index, rank: previewRank(nameOf(item)) }))
    .sort((a, b) => a.rank - b.rank || a.index - b.index)
    .map(({ item }) => item);
}

export function ownModulesLast<T>(items: readonly T[], nameOf: (item: T) => string): T[] {
  const own = items.filter((item) => isOwnModule(nameOf(item)));
  return [...items.filter((item) => !isOwnModule(nameOf(item))), ...own];
}

interface TargetedMod {
  compatibility?: Record<string, Record<string, unknown>>;
}

export function packModsFor<T extends TargetedMod>(mods: readonly T[], gameVersion: string, loader: string): T[] {
  return mods.filter((mod) => mod.compatibility?.[gameVersion]?.[loader] !== undefined);
}
