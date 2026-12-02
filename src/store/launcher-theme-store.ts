import { create } from "zustand";
import { persist } from "zustand/middleware";
import { calculateColorVariants, type AccentColor } from "./useThemeStore";
import { getOwnedThemes } from "../services/nrc-service";
import { MinecraftAuthService } from "../services/minecraft-auth-service";
import { usableThemes } from "../lib/launcher-themes";
import type { LauncherTheme } from "../types/launcherTheme";
import { log } from "../utils/logging-utils";

export { themeBackground, type ThemeBackground } from "../lib/launcher-themes";

export const themeAccentColor = (theme: LauncherTheme): AccentColor =>
  ({ name: theme.name, ...calculateColorVariants(theme.accent) }) as AccentColor;

interface LauncherThemeState {
  selectedThemeId: string | null;
  ownedThemes: LauncherTheme[];
  ownerId: string | null;
  originalAccentColor: AccentColor | null;
  selectTheme: (themeId: string | null) => void;
  refreshOwnedThemes: () => Promise<void>;
  setOriginalAccentColor: (color: AccentColor | null) => void;
  getSelectedTheme: () => LauncherTheme | null;
}

let refreshRequest = 0;

export const useLauncherThemeStore = create<LauncherThemeState>()(
  persist(
    (set, get) => ({
      selectedThemeId: null,
      ownedThemes: [],
      ownerId: null,
      originalAccentColor: null,

      selectTheme: (themeId: string | null) => {
        set({ selectedThemeId: themeId });
      },

      refreshOwnedThemes: async () => {
        const request = ++refreshRequest;
        try {
          const ownerId = (await MinecraftAuthService.getActiveAccount())?.id ?? null;
          if (request !== refreshRequest) return;
          if (ownerId !== get().ownerId) set({ ownerId, ownedThemes: [] });
          if (!ownerId) return;
          const ownedThemes = usableThemes(await getOwnedThemes());
          if (request !== refreshRequest) return;
          set({ ownedThemes });
        } catch (error) {
          log("error", `[LauncherTheme] Could not load owned themes: ${error}`);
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
      partialize: ({ selectedThemeId, ownedThemes, ownerId, originalAccentColor }) => ({
        selectedThemeId,
        ownedThemes,
        ownerId,
        originalAccentColor,
      }),
    }
  )
);
