export type DroppedKind =
  | "Modpack"
  | "Mod"
  | "ResourcePack"
  | "ShaderPack"
  | "DataPack"
  | "ResourceAndDataPack"
  | "World"
  | "Schematic"
  | "Unknown";

export type DropTarget = Exclude<DroppedKind, "ResourceAndDataPack">;

export const DROP_TARGET_LABELS: Partial<Record<DropTarget, string>> = {
  Mod: "profiles.content.mods",
  ResourcePack: "profiles.content.resourcePacks",
  ShaderPack: "profiles.content.shaderPacks",
  DataPack: "profiles.content.dataPacks",
  World: "profiles.tabs.worlds",
  Schematic: "dragdrop.schematics",
};

const MODPACK_FILE = /\.(noriskpack|mrpack|zip)$/i;
const ZIP_FILE = /\.zip(\.disabled)?$/i;
const TABS_WITH_ZIP_FILES = ["ResourcePack", "ShaderPack", "DataPack"];

export function isModpackFile(path: string): boolean {
  return MODPACK_FILE.test(path);
}

export function fileNameOf(path: string): string {
  return path.split(/[/\\]/).pop() || path;
}

export function worldNameOf(path: string): string {
  return fileNameOf(path).replace(/\.zip$/i, "");
}

export function dropTarget(path: string, kind: DroppedKind, openTab: string | null): DropTarget {
  if (kind === "ResourceAndDataPack") {
    return openTab === "DataPack" ? "DataPack" : "ResourcePack";
  }
  if (kind === "Mod" && openTab === "DataPack" && ZIP_FILE.test(path)) return "DataPack";
  if (kind !== "Unknown") return kind;
  if (openTab && TABS_WITH_ZIP_FILES.includes(openTab) && ZIP_FILE.test(path)) {
    return openTab as DropTarget;
  }
  return isModpackFile(path) ? "Modpack" : "Unknown";
}

export function groupByTarget(
  paths: string[],
  kinds: DroppedKind[],
  openTab: string | null,
): Map<DropTarget, string[]> {
  const groups = new Map<DropTarget, string[]>();
  paths.forEach((path, index) => {
    const target = dropTarget(path, kinds[index], openTab);
    groups.set(target, [...(groups.get(target) ?? []), path]);
  });
  return groups;
}
