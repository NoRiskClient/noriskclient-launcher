import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { cn } from "../../lib/utils";
import { score, type Vote } from "../../lib/mcreal-votes";
import { McRealRollingNumber } from "./reel/McRealRollingNumber";

const ICONS = {
  up: { on: "solar:alt-arrow-up-bold", off: "solar:alt-arrow-up-linear" },
  down: { on: "solar:alt-arrow-down-bold", off: "solar:alt-arrow-down-linear" },
};

interface McRealVotePillProps {
  likes: number;
  dislikes: number;
  myVote: Vote;
  onVote: (pressed: "up" | "down") => void;
  disabled?: boolean;
  compact?: boolean;
  vertical?: boolean;
}

export function McRealVotePill({
  likes,
  dislikes,
  myVote,
  onVote,
  disabled = false,
  compact = false,
  vertical = false,
}: McRealVotePillProps) {
  const { t } = useTranslation();
  const iconSize = compact ? "h-4 w-4" : vertical ? "h-6 w-6" : "h-5 w-5";
  const value = score({ likes, dislikes });

  const button = (pressed: "up" | "down") => {
    const active = myVote === (pressed === "up");
    const tint = pressed === "up" ? "text-green-400" : "text-red-400";
    return (
      <button
        type="button"
        disabled={disabled}
        onClick={() => onVote(pressed)}
        aria-label={t(`mcreal.vote.${pressed}`)}
        aria-pressed={active}
        className={cn("flex items-center justify-center bg-transparent", compact ? "h-7 w-7" : vertical ? "h-11 w-11" : "h-9 w-9", active ? tint : vertical ? "text-white" : "fw-muted")}
      >
        <Icon icon={ICONS[pressed][active ? "on" : "off"]} className={iconSize} />
      </button>
    );
  };

  return (
    <div
      className={cn(
        "themed-radius flex items-center",
        vertical ? "flex-col bg-black/45 py-1" : "bg-white/5",
        disabled && "opacity-50",
      )}
    >
      {button("up")}
      <McRealRollingNumber
        value={value}
        className={cn(
          "min-w-[1.5rem] justify-center",
          compact ? "fw-meta" : "fw-name",
          value > 0 ? "text-green-400" : value < 0 ? "text-red-400" : vertical ? "text-white" : "fw-ink",
        )}
      />
      {button("down")}
    </div>
  );
}
