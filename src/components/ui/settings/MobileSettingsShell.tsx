import { Fragment, useState } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { useThemeStore } from "../../../store/useThemeStore";
import { useLauncherSurface } from "../../layout/LauncherBackdrop";
import { withAlpha } from "../../../lib/color";
import { tapHaptic } from "../../../lib/haptics";
import { SearchWithFilters } from "../SearchWithFilters";
import { SettingsSearchContext } from "./SettingsSearchContext";
import { useBackHandler } from "../../../mobile/useBackHandler";
import { useSettingsShellSearch, type SettingsShellProps, type SettingsShellTab } from "./settings-shell-model";
import { BetaBadge } from "../BetaBadge";

export function MobileSettingsShell<T extends SettingsShellTab>({
  title,
  onClose,
  tabs,
  activeTab,
  onSelectTab,
  renderTab,
  search: outerSearch,
  searchableTabs,
}: SettingsShellProps<T>) {
  const { t } = useTranslation();
  const accent = useThemeStore((s) => s.accentColor.value);
  const { style: surfaceStyle } = useLauncherSurface("settings");
  const ownSearch = useSettingsShellSearch();
  const search = outerSearch ?? ownSearch;
  const [openTab, setOpenTab] = useState<T | null>(() => (tabs.length === 1 ? tabs[0] : null));
  const searched = searchableTabs ?? tabs.map((tab) => tab.id);
  const showingResults = !openTab && search.query.length > 0 && searched.length > 0;

  const open = (tab: T) => {
    tapHaptic();
    search.setValue("");
    onSelectTab(tab.id);
    setOpenTab(tab);
  };

  const back = () => (tabs.length > 1 && openTab ? setOpenTab(null) : onClose());
  useBackHandler(true, back);

  return (
    <div
      className="fixed inset-0 z-[1000] flex flex-col pt-[env(safe-area-inset-top)] text-white"
      style={surfaceStyle}
    >
      <header className="flex shrink-0 items-center gap-2 px-2 py-2">
        <button type="button" className="flex h-11 w-11 items-center justify-center bg-transparent" onClick={back}>
          <Icon icon={openTab && tabs.length > 1 ? "solar:alt-arrow-left-linear" : "solar:close-circle-linear"} className="h-7 w-7" />
        </button>
        <h1 className="min-w-0 flex-1 truncate font-minecraft text-2xl normal-case">{openTab ? openTab.label : title}</h1>
      </header>

      <div
        className="custom-scrollbar min-h-0 flex-1 overflow-y-auto overflow-x-hidden overscroll-contain px-4"
        style={{ paddingBottom: "calc(env(safe-area-inset-bottom) + 24px)" }}
      >
        {openTab ? (
          <SettingsSearchContext.Provider value="">{renderTab(activeTab)}</SettingsSearchContext.Provider>
        ) : (
          <>
            <div className="pb-4 pt-1">
              <SearchWithFilters
                placeholder={t("common.search")}
                searchValue={search.value}
                onSearchChange={search.setValue}
                showSort={false}
                showFilter={false}
                compact
                className="w-full"
              />
            </div>
            {showingResults ? (
              <SettingsSearchContext.Provider value={search.query}>
                <div className="space-y-6">
                  {searched.map((id) => (
                    <Fragment key={id}>{renderTab(id)}</Fragment>
                  ))}
                </div>
              </SettingsSearchContext.Provider>
            ) : (
              <div
                className="themed-radius overflow-hidden border"
                style={{ borderColor: `${accent}40`, backgroundColor: withAlpha(accent, 0.12) }}
              >
                {tabs.map((tab, index) => (
                  <button
                    key={tab.id}
                    type="button"
                    onClick={() => open(tab)}
                    className="flex w-full items-center gap-3 bg-transparent px-4 py-3.5 text-left active:bg-white/5"
                    style={index > 0 ? { borderTop: `1px solid ${accent}26` } : undefined}
                  >
                    <span
                      className="themed-radius flex h-9 w-9 shrink-0 items-center justify-center"
                      style={{ backgroundColor: withAlpha(accent, 0.25), color: accent }}
                    >
                      <Icon icon={tab.icon} className="h-5 w-5" />
                    </span>
                    <span className="min-w-0 flex-1 truncate font-smallcaps text-lg">{tab.label}</span>
                    {tab.beta && <BetaBadge />}
                    <Icon icon="solar:alt-arrow-right-linear" className="h-5 w-5 text-white/40" />
                  </button>
                ))}
              </div>
            )}
          </>
        )}
      </div>
    </div>
  );
}
