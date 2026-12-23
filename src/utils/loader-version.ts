const STABLE_TAG = /\s*\(stable\)\s*$/i;

export function withoutStableTag(version: string): string {
  return version.replace(STABLE_TAG, "");
}

export function preferredLoaderVersion(newestFirst: string[]): string | null {
  return newestFirst.find((version) => STABLE_TAG.test(version)) ?? newestFirst[0] ?? null;
}
