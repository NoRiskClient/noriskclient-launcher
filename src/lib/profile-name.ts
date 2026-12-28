const TRAILING_DOTS_AND_SPACES = /[ .]+$/;

export function finalProfileName(name: string): string {
  return name.trim().replace(TRAILING_DOTS_AND_SPACES, "");
}
