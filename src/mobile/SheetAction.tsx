import { Icon } from "@iconify/react";
import { cn } from "../lib/utils";

interface SheetActionProps {
  icon: string;
  label: string;
  danger?: boolean;
  onClick: () => void;
}

export function SheetAction({ icon, label, danger = false, onClick }: SheetActionProps) {
  return (
    <button
      type="button"
      onClick={onClick}
      className={cn("themed-radius flex w-full items-center gap-3 bg-transparent px-2 py-3 text-left active:bg-white/5", danger ? "text-red-400" : "text-white")}
    >
      <Icon icon={icon} className="h-5 w-5" />
      <span className="fw-name">{label}</span>
    </button>
  );
}
