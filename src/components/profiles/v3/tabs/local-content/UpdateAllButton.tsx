import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { Tooltip } from "../../../../ui/Tooltip";

interface UpdateAllButtonProps {
  count: number;
  updating: boolean;
  disabled: boolean;
  onClick: () => void;
}

export function UpdateAllButton({ count, updating, disabled, onClick }: UpdateAllButtonProps) {
  const { t } = useTranslation();
  const visible = count > 0 || updating;

  return (
    <div className="h-8 w-16 flex-shrink-0">
      {visible && (
        <Tooltip content={t("profiles.v3.toolbar.updateAllTitle", { count })}>
          <button
            type="button"
            aria-label={t("profiles.v3.toolbar.updateAll")}
            disabled={disabled || updating}
            onClick={onClick}
            className="flex h-8 w-16 items-center justify-center gap-2 font-smallcaps text-base text-emerald-400 transition-colors animate-in fade-in duration-200 enabled:hover:bg-emerald-400/10 enabled:hover:text-emerald-300 disabled:cursor-wait disabled:opacity-50"
          >
            <Icon
              icon={updating ? "solar:refresh-bold" : "solar:arrow-up-bold"}
              className={`h-3 w-3 flex-shrink-0 ${updating ? "animate-spin" : ""}`}
            />
            {count > 0 && <span className="-translate-y-px">{count}</span>}
          </button>
        </Tooltip>
      )}
    </div>
  );
}
