import { useEffect, useRef } from "react";
import { useLauncherThemeStore, themeAccentColor, themeBackground } from "../store/launcher-theme-store";
import { useThemeStore, ACCENT_COLORS } from "../store/useThemeStore";

export function useLauncherTheme() {
  const {
    selectedThemeId,
    ownedThemes,
    originalAccentColor,
    selectTheme,
    refreshOwnedThemes,
    setOriginalAccentColor,
    getSelectedTheme,
  } = useLauncherThemeStore();

  const { accentColor, setAccentColor } = useThemeStore();
  const isApplyingTheme = useRef(false);
  // Only a theme the account owns counts as selected
  const selectedTheme = getSelectedTheme();
  const themeAccent = selectedTheme ? themeAccentColor(selectedTheme) : null;

  useEffect(() => {
    if (isApplyingTheme.current) return;

    if (themeAccent) {
      // Save original accent color if not already saved
      if (!originalAccentColor) {
        setOriginalAccentColor(accentColor);
      }

      // Apply theme accent color if different
      if (accentColor.value !== themeAccent.value) {
        isApplyingTheme.current = true;
        setAccentColor(themeAccent);
        setTimeout(() => {
          isApplyingTheme.current = false;
        }, 100);
      }
    } else {
      // Restore original accent color when theme is deselected
      if (originalAccentColor) {
        const presetColor = Object.values(ACCENT_COLORS).find(
          (c) => c.value === originalAccentColor.value
        );
        if (presetColor || originalAccentColor.isCustom) {
          isApplyingTheme.current = true;
          setAccentColor(originalAccentColor);
          setTimeout(() => {
            isApplyingTheme.current = false;
          }, 100);
        }
        setOriginalAccentColor(null);
      }
    }
  }, [themeAccent?.value, originalAccentColor, accentColor.value, setAccentColor, setOriginalAccentColor]);

  const toggleTheme = (themeId: string) => {
    selectTheme(selectedThemeId === themeId ? null : themeId);
  };

  return {
    selectedThemeId: selectedTheme?.id ?? null,
    selectedTheme,
    selectedThemeBackground: themeBackground(selectedTheme),
    isThemeActive: selectedTheme !== null,
    themes: ownedThemes,
    toggleTheme,
    refreshOwnedThemes,
  };
}
