const CUSTOM_LICENSE_PREFIX = "LicenseRef-";

export function licenseName(license: { id: string; name: string }): string {
  if (license.name) return license.name;
  if (!license.id.startsWith(CUSTOM_LICENSE_PREFIX)) return license.id;
  return license.id.slice(CUSTOM_LICENSE_PREFIX.length).replaceAll("-", " ");
}
