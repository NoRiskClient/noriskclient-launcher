import type { ReactNode } from "react";
import { useThemeStore } from "../../../store/useThemeStore";

interface WizardChoiceCardProps {
  title: string;
  subtitle?: string;
  backgroundImage: string;
  selected: boolean;
  disabled?: boolean;
  badge?: ReactNode;
  onSelect: () => void;
}

export function WizardChoiceCard({
  title,
  subtitle,
  backgroundImage,
  selected,
  disabled = false,
  badge,
  onSelect,
}: WizardChoiceCardProps) {
  const accentColor = useThemeStore((state) => state.accentColor);
  const isSelected = selected && !disabled;
  const overlay = disabled ? "bg-black/80" : isSelected ? "bg-black/40" : "bg-black/60";

  return (
    <div
      className={`relative overflow-hidden h-28 rounded-lg p-4 transition-all duration-200 ${
        disabled
          ? "pointer-events-none cursor-not-allowed opacity-50"
          : isSelected
          ? "cursor-pointer border-2 border-current hover:bg-current/15"
          : "cursor-pointer border-2 border-transparent hover:bg-black/30"
      }`}
      style={{
        backgroundImage: `url('${backgroundImage}')`,
        backgroundSize: "cover",
        backgroundPosition: "center",
        backgroundRepeat: "no-repeat",
        border: disabled ? "none" : undefined,
        ...(isSelected ? { borderColor: accentColor.value, color: accentColor.value } : {}),
      }}
      onClick={() => !disabled && onSelect()}
    >
      {badge && !disabled && <div className="absolute right-2 top-2 z-20">{badge}</div>}
      <div className={`absolute inset-0 transition-all duration-200 ${overlay}`} />
      <div className="relative z-10 flex h-full flex-col items-center justify-center text-center">
        <h4 className="font-smallcaps text-xl text-white drop-shadow-lg">{title}</h4>
        {subtitle && <p className="mt-1 font-smallcaps text-base text-white/70">{subtitle}</p>}
      </div>
    </div>
  );
}
