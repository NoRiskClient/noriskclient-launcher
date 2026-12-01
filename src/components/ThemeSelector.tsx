import { useTranslation } from "react-i18next";
import { Icon } from "@iconify/react";
import { cn } from "../lib/utils";
import { useLauncherTheme } from "../hooks/useLauncherTheme";

interface ThemeSelectorProps {
  disabled?: boolean;
}

export function ThemeSelector({ disabled }: ThemeSelectorProps) {
  const { t } = useTranslation();
  const { selectedThemeId, toggleTheme, themes } = useLauncherTheme();

  if (themes.length === 0) {
    return <p className="text-sm text-white/50 font-minecraft">{t("settings.theme.none")}</p>;
  }

  return (
    <div className="flex flex-wrap gap-3">
      {themes.map((theme) => {
        const isSelected = selectedThemeId === theme.id;

        return (
          <button
            key={theme.id}
            onClick={() => {
              if (!disabled) {
                toggleTheme(theme.id);
              }
            }}
            disabled={disabled}
            className={cn(
              "relative flex items-center gap-3 px-4 py-3 rounded-lg border-2 transition-all duration-200",
              isSelected
                ? "border-white/60 bg-white/10"
                : "border-[#ffffff20] bg-black/20",
              disabled
                ? "opacity-40 cursor-not-allowed"
                : "hover:border-[#ffffff40] hover:bg-white/5 cursor-pointer"
            )}
          >
            <div
              className={cn(
                "w-8 h-8 rounded-md border-2 border-white/20 shadow-lg transition-transform",
                isSelected && "scale-105"
              )}
              style={{
                backgroundColor: theme.accent,
                boxShadow: isSelected ? `0 0 12px ${theme.accent}50` : undefined,
              }}
            />
            <span
              className={cn(
                "font-minecraft text-base transition-colors",
                isSelected ? "text-white" : "text-white/80"
              )}
            >
              {theme.name}
            </span>
            {isSelected && (
              <Icon
                icon="solar:check-circle-bold"
                className="w-5 h-5 text-white absolute top-2 right-2"
              />
            )}
          </button>
        );
      })}
    </div>
  );
}
