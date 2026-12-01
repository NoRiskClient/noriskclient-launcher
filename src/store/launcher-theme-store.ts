import { create } from "zustand";
import { persist } from "zustand/middleware";
import { calculateColorVariants, type AccentColor } from "./useThemeStore";
import { getOwnedThemes } from "../services/nrc-service";
import type { LauncherTheme } from "../types/launcherTheme";

export type ThemeBackground = { url: string; type: "image" | "video" };

/** The theme's accent, with the shades derived from its one base colour. */
export const themeAccentColor = (theme: LauncherTheme): AccentColor =>
  ({ name: theme.name, ...calculateColorVariants(theme.accent) }) as AccentColor;

/** The theme's background, or null for a kind the launcher doesn't know. */
export const themeBackground = (theme: LauncherTheme | null): ThemeBackground | null => {
  const kind = theme?.background.kind;
  if (!theme || (kind !== "image" && kind !== "video")) return null;
  return { url: theme.background.url, type: kind };
};

interface LauncherThemeState {
  // Currently selected theme (null means no theme, use custom accent color)
  selectedThemeId: string | null;
  // Themes the active account owns, as the backend last said (kept for offline starts)
  ownedThemes: LauncherTheme[];
  // Original accent color before theme was applied (to restore when deselecting)
  originalAccentColor: AccentColor | null;
  // Actions
  selectTheme: (themeId: string | null) => void;
  refreshOwnedThemes: () => Promise<void>;
  setOriginalAccentColor: (color: AccentColor | null) => void;
  // The selected theme, if the account owns it
  getSelectedTheme: () => LauncherTheme | null;
}

export const useLauncherThemeStore = create<LauncherThemeState>()(
  persist(
    (set, get) => ({
      selectedThemeId: null,
      ownedThemes: [],
      originalAccentColor: null,

      selectTheme: (themeId: string | null) => {
        set({ selectedThemeId: themeId });
      },

      refreshOwnedThemes: async () => {
        try {
          set({ ownedThemes: await getOwnedThemes() });
        } catch (error) {
          console.error("[LauncherTheme] Could not load owned themes:", error);
        }
      },

      setOriginalAccentColor: (color: AccentColor | null) => {
        set({ originalAccentColor: color });
      },

      getSelectedTheme: () => {
        const { selectedThemeId, ownedThemes } = get();
        if (!selectedThemeId) return null;
        return ownedThemes.find((theme) => theme.id === selectedThemeId) ?? null;
      },
    }),
    {
      name: "launcher-theme-storage",
      partialize: ({ selectedThemeId, ownedThemes, originalAccentColor }) => ({
        selectedThemeId,
        ownedThemes,
        originalAccentColor,
      }),
    }
  )
);
