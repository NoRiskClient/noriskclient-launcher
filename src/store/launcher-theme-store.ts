import { create } from "zustand";
import { persist } from "zustand/middleware";
import type { AccentColor } from "./useThemeStore";
import { getOwnedThemes } from "../services/nrc-service";

export interface LauncherTheme {
  id: string;
  name: string;
  accentColor: AccentColor;
  backgroundImage?: string; // Path to background image (only for play screen)
}

export const LAUNCHER_THEMES: Record<string, LauncherTheme> = {
  christmas_theme: {
    id: "christmas_theme",
    name: "Christmas Theme",
    accentColor: {
      name: "Christmas Blue",
      value: "#4A90D9",
      hoverValue: "#3A7BC8",
      light: "#6BA3E3",
      dark: "#2E5A8A",
      shadowValue: "rgba(74, 144, 217, 0.5)",
      isCustom: true,
    },
    backgroundImage: "/themes/christmas_theme.png",
  },
};

interface LauncherThemeState {
  // Currently selected theme (null means no theme, use custom accent color)
  selectedThemeId: string | null;
  // Themes the active account owns, as the backend last said (kept for offline starts)
  ownedThemeIds: string[];
  // Original accent color before theme was applied (to restore when deselecting)
  originalAccentColor: AccentColor | null;
  // Actions
  selectTheme: (themeId: string | null) => void;
  refreshOwnedThemes: () => Promise<void>;
  isThemeUnlocked: (themeId: string) => boolean;
  setOriginalAccentColor: (color: AccentColor | null) => void;
  getSelectedTheme: () => LauncherTheme | null;
}

export const useLauncherThemeStore = create<LauncherThemeState>()(
  persist(
    (set, get) => ({
      selectedThemeId: null,
      ownedThemeIds: [],
      originalAccentColor: null,

      selectTheme: (themeId: string | null) => {
        set({ selectedThemeId: themeId });
      },

      refreshOwnedThemes: async () => {
        try {
          set({ ownedThemeIds: await getOwnedThemes() });
        } catch (error) {
          console.error("[LauncherTheme] Could not load owned themes:", error);
        }
      },

      isThemeUnlocked: (themeId: string) =>
        themeId in LAUNCHER_THEMES && get().ownedThemeIds.includes(themeId),

      setOriginalAccentColor: (color: AccentColor | null) => {
        set({ originalAccentColor: color });
      },

      getSelectedTheme: () => {
        const { selectedThemeId } = get();
        if (!selectedThemeId) return null;
        return LAUNCHER_THEMES[selectedThemeId] || null;
      },
    }),
    {
      name: "launcher-theme-storage",
      partialize: ({ selectedThemeId, ownedThemeIds, originalAccentColor }) => ({
        selectedThemeId,
        ownedThemeIds,
        originalAccentColor,
      }),
    }
  )
);
