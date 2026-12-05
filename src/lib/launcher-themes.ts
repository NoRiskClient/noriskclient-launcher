import type { LauncherTheme } from "../types/launcherTheme";

export type ThemeBackground = { url: string; type: "image" | "video" };

const ACCENT = /^#[0-9a-f]{6}$/i;
const WEB_MEDIA = /^https:\/\//i;

export function usableThemes(themes: LauncherTheme[]): LauncherTheme[] {
  return themes.filter((theme) => ACCENT.test(theme.accent));
}

export function themeBackground(theme: LauncherTheme | null): ThemeBackground | null {
  if (!theme) return null;
  const { kind, url } = theme.background;
  if ((kind !== "image" && kind !== "video") || !WEB_MEDIA.test(url)) return null;
  return { url, type: kind };
}
