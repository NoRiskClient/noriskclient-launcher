import { useEffect, useState, type ReactNode, type Ref } from "react";

const SEARCH_DEBOUNCE_MS = 150;

export interface SettingsShellTab {
  id: string;
  label: string;
  icon: string;
  beta?: boolean;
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

export interface SettingsShellProps<T extends SettingsShellTab> {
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
