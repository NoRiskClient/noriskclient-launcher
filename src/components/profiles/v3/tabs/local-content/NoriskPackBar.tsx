import type { ReactNode } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";

const PREVIEW_ICON_COUNT = 9;

interface NoriskPackBarProps {
  packSelected: boolean;
  loading: boolean;
  iconUrls: (string | null)[];
  count: number;
  onToggle?: () => void;
  countLabelKey?: string;
  trailing?: ReactNode;
  emptyLabel?: string;
  collapsed?: boolean;
}

export function NoriskPackBar({ packSelected, loading, iconUrls, count, onToggle, countLabelKey = "profiles.v3.noriskPack.provided", trailing, emptyLabel, collapsed }: NoriskPackBarProps) {
  const { t } = useTranslation();
  const previewIcons = iconUrls.slice(0, PREVIEW_ICON_COUNT);
  const hiddenIconCount = count - previewIcons.length;

  return (
    <div className="flex h-10 items-center gap-2 px-1">
      {!loading && packSelected && count === 0 && emptyLabel && (
        <span className="flex min-w-0 items-center gap-2 truncate font-minecraft text-xs text-white/40">
          <Icon icon="solar:info-circle-linear" className="h-4 w-4 flex-shrink-0" />
          {emptyLabel}
        </span>
      )}
      {!loading && !packSelected && (
        <span className="truncate font-minecraft text-xs text-white/40">{t("profiles.v3.noriskPack.none")}</span>
      )}
      <PreviewArea onToggle={onToggle} collapsed={collapsed} disabled={loading || count === 0}>
        {loading ? (
          <div className="hidden items-center py-1 pl-2 md:flex">
            {Array.from({ length: PREVIEW_ICON_COUNT }, (_, index) => (
              <div key={index} className="-ml-2.5 h-8 w-8 flex-shrink-0 animate-pulse rounded-md border border-white/10 bg-neutral-800 first:ml-0" />
            ))}
          </div>
        ) : previewIcons.length > 0 && (
          <div className="hidden min-w-0 items-center overflow-hidden py-1 pl-2 md:flex">
            {previewIcons.map((url, index) => (
              <div
                key={index}
                className="-ml-2.5 flex h-8 w-8 flex-shrink-0 items-center justify-center overflow-hidden rounded-md border border-white/10 bg-neutral-900 shadow-[-2px_0_4px_rgba(0,0,0,0.45)] first:ml-0 first:shadow-none"
              >
                {url ? (
                  <img src={url} alt="" className="h-full w-full object-cover" style={{ imageRendering: "pixelated" }} />
                ) : (
                  <Icon icon="solar:bolt-bold-duotone" className="h-4 w-4 text-white/40" />
                )}
              </div>
            ))}
            {hiddenIconCount > 0 && (
              <span className="ml-2 flex h-8 min-w-8 flex-shrink-0 items-center justify-center rounded bg-white/5 px-1.5 font-minecraft text-[10px] text-white/50">
                +{hiddenIconCount}
              </span>
            )}
          </div>
        )}
        {!loading && packSelected && count > 0 && (
          <span className="ml-3 truncate font-minecraft text-xs text-white/45">
            {t(countLabelKey, { count })}
          </span>
        )}
      </PreviewArea>
      {trailing && <div className="flex-shrink-0">{trailing}</div>}
    </div>
  );
}

const PREVIEW_AREA_CLASS = "flex h-10 min-w-0 flex-1 items-center rounded-md";

interface PreviewAreaProps {
  onToggle?: () => void;
  collapsed?: boolean;
  disabled: boolean;
  children: ReactNode;
}

function PreviewArea({ onToggle, collapsed, disabled, children }: PreviewAreaProps) {
  if (!onToggle) return <div className={PREVIEW_AREA_CLASS}>{children}</div>;
  return (
    <button
      type="button"
      onClick={onToggle}
      disabled={disabled}
      className={`group/preview ${PREVIEW_AREA_CLASS} -ml-1 outline-none transition-colors hover:bg-white/[0.03] focus-visible:ring-1 focus-visible:ring-white/30 disabled:cursor-default disabled:hover:bg-transparent`}
    >
      {!disabled && (
        <Icon
          icon="solar:alt-arrow-down-linear"
          className="mr-0.5 h-3.5 w-3.5 flex-shrink-0 text-white/35 transition-transform duration-200 group-hover/preview:text-white/70"
          style={{ transform: collapsed ? "rotate(-90deg)" : undefined }}
        />
      )}
      {children}
    </button>
  );
}
