import { Fragment, useCallback, useEffect, useRef, useState, type ReactNode, type Ref } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { cn } from "../../../lib/utils";
import { useThemeStore } from "../../../store/useThemeStore";
import { Modal } from "../Modal";
import { SearchWithFilters } from "../SearchWithFilters";
import { SettingsSearchContext } from "./SettingsSearchContext";

const SEARCH_DEBOUNCE_MS = 150;

export interface SettingsShellTab {
  id: string;
  label: string;
  icon: string;
}

export interface SettingsShellSearch {
  value: string;
  setValue: (value: string) => void;
  query: string;
}

export function useSettingsShellSearch(): SettingsShellSearch {
  const [value, setValue] = useState("");
  const [debounced, setDebounced] = useState("");
  useEffect(() => {
    const id = setTimeout(() => setDebounced(value), SEARCH_DEBOUNCE_MS);
    return () => clearTimeout(id);
  }, [value]);
  return { value, setValue, query: debounced.trim().toLowerCase() };
}

interface SettingsShellProps<T extends SettingsShellTab> {
  title: string;
  titleIcon?: string;
  onClose: () => void;
  headerActions?: ReactNode;
  className?: string;
  tabs: T[];
  activeTab: string;
  onSelectTab: (id: string) => void;
  renderTab: (id: string) => ReactNode;
  renderTabExtra?: (tab: T) => ReactNode;
  search?: SettingsShellSearch;
  searchableTabs?: string[];
  sidebarRef?: Ref<HTMLDivElement>;
  sidebarListRef?: Ref<HTMLDivElement>;
  contentRef?: Ref<HTMLDivElement>;
}

function assignRef<T>(ref: Ref<T> | undefined, value: T | null) {
  if (typeof ref === "function") ref(value);
  else if (ref) (ref as { current: T | null }).current = value;
}

export function SettingsShell<T extends SettingsShellTab>({
  title,
  titleIcon = "solar:settings-bold",
  onClose,
  headerActions,
  className,
  tabs,
  activeTab,
  onSelectTab,
  renderTab,
  renderTabExtra,
  search: outerSearch,
  searchableTabs,
  sidebarRef,
  sidebarListRef,
  contentRef,
}: SettingsShellProps<T>) {
  const { t } = useTranslation();
  const accentColor = useThemeStore((state) => state.accentColor);
  const ownSearch = useSettingsShellSearch();
  const search = outerSearch ?? ownSearch;
  const query = search.query;
  const content = useRef<HTMLDivElement | null>(null);
  const setContent = useCallback(
    (node: HTMLDivElement | null) => {
      content.current = node;
      assignRef(contentRef, node);
    },
    [contentRef],
  );

  useEffect(() => {
    if (content.current) content.current.scrollTop = 0;
  }, [activeTab, query]);

  const selectTab = (id: string) => {
    search.setValue("");
    onSelectTab(id);
  };

  const searched = searchableTabs ?? tabs.map((tab) => tab.id);
  const body = query && searched.length > 0 ? (
    <div className="space-y-6">
      {[activeTab, ...searched.filter((id) => id !== activeTab)]
        .filter((id) => searched.includes(id))
        .map((id) => (
          <Fragment key={id}>{renderTab(id)}</Fragment>
        ))}
    </div>
  ) : (
    renderTab(activeTab)
  );

  return (
    <Modal
      title={title}
      titleIcon={<Icon icon={titleIcon} className="w-8 h-8" />}
      onClose={onClose}
      width="xl"
      className={cn("!max-w-6xl h-[85vh] min-h-[600px] flex flex-col", className)}
      headerActions={headerActions}
    >
      <div className="flex h-full p-4 gap-2">
        <div ref={sidebarRef} className="w-64 flex flex-col flex-shrink-0">
          <div className="px-1 pb-3">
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
          <div ref={sidebarListRef} className="space-y-0 flex-1 overflow-y-auto custom-scrollbar">
            {tabs.map((tab) => {
              const isActive = activeTab === tab.id;
              return (
                <div key={tab.id}>
                  <button
                    className={cn(
                      "w-full text-left px-3 py-2.5 rounded-lg transition-colors border-0 outline-none flex items-center gap-3",
                      isActive
                        ? "text-white"
                        : "bg-transparent text-white/60 hover:bg-white/5 hover:text-white/90",
                    )}
                    style={isActive ? { backgroundColor: `${accentColor.value}26` } : undefined}
                    onClick={() => selectTab(tab.id)}
                  >
                    <Icon
                      icon={tab.icon}
                      className="w-6 h-6 transition-colors duration-200"
                      style={{ color: isActive ? accentColor.value : undefined }}
                    />
                    <span
                      className={cn(
                        "font-smallcaps text-lg transition-colors duration-200",
                        isActive && "font-medium",
                      )}
                    >
                      {tab.label}
                    </span>
                  </button>
                  {isActive && !query && renderTabExtra?.(tab)}
                </div>
              );
            })}
          </div>
        </div>

        <div className="flex items-center">
          <div className="border-l border-white/10 mx-4 my-3 h-[85%]"></div>
        </div>

        <div className="flex-1 flex flex-col min-w-0 overflow-hidden">
          <div
            ref={setContent}
            className="flex-1 py-2 px-5 overflow-y-auto overflow-x-hidden custom-scrollbar min-w-0"
          >
            <SettingsSearchContext.Provider value={query}>{body}</SettingsSearchContext.Provider>
          </div>
        </div>
      </div>
    </Modal>
  );
}
