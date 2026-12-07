import { useTranslation } from "react-i18next";
import { cn } from "../../lib/utils";

export function BetaBadge({ className }: { className?: string }) {
  const { t } = useTranslation();
  return (
    <span
      className={cn(
        "rounded border border-amber-400/50 bg-amber-400/30 px-1.5 py-0.5 text-[10px] font-minecraft uppercase leading-none text-amber-200",
        className,
      )}
    >
      {t("common.beta")}
    </span>
  );
}
