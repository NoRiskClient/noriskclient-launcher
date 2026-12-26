import type { ReactNode } from "react";

import { cn } from "../../../lib/utils";

export function Choice({
  on,
  disabled,
  onPick,
  children,
}: {
  on: boolean;
  disabled: boolean;
  onPick: () => void;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      onClick={onPick}
      disabled={disabled}
      aria-pressed={on}
      className={cn(
        "rounded border px-2 py-2.5 font-minecraft text-xs leading-tight transition-colors",
        on ? "border-white/20 bg-white/10 text-white" : "border-white/10 bg-black/30 text-white/60",
        disabled
          ? "cursor-not-allowed opacity-40"
          : !on && "hover:border-white/20 hover:bg-white/5 hover:text-white",
      )}
    >
      {children}
    </button>
  );
}
