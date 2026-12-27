import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { VirtuosoGrid } from "react-virtuoso";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router-dom";
import { toast } from "react-hot-toast";
import type { Profile } from "../../../../types/profile";
import { ModPlatform, type UnifiedVersion } from "../../../../types/unified";
import {
  type LocalContentItem,
  type LocalContentType,
  useLocalContentManager,
} from "../../../../hooks/useLocalContentManager";
import { useVersionOptions } from "../../../../hooks/useVersionOptions";
import { versionLoadersForContent } from "../../../../utils/mod-install";
import { getUpdateIdentifier } from "../../../../utils/update-identifier-utils";
import * as FeatureFlagsService from "../../../../services/feature-flags-service";
import { useThemeStore } from "../../../../store/useThemeStore";
import { useAppDragDropStore } from "../../../../store/appStore";
import { ContentType as BackendContentType } from "../../../../types/content";
import { Tooltip } from "../../../ui/Tooltip";
import { ModUpdateText } from "../../../ui/ModUpdateText";
import { ConfirmDeleteDialog } from "../../../modals/ConfirmDeleteDialog";
import { BrowseContentSideSheetV3 } from "../BrowseContentSideSheetV3";
import { preloadIcons } from "../../../../lib/icon-utils";
import { EmptyStateV3 } from "../shared/EmptyStateV3";
import { FloatingActionBar, useSelectAllUndo, type FABActionConfig } from "../shared/FloatingActionBar";
import { SearchWithFilters } from "../../../ui/SearchWithFilters";
import { ContentActionButtons, type ContentActionButton } from "../../../ui/ContentActionButtons";
import type { DropdownOption } from "../../../ui/CustomDropdown";
import { ContentTile } from "./local-content/ContentTile";
import { UpdateAllButton } from "./local-content/UpdateAllButton";
import { NoriskPackSelector } from "./local-content/NoriskPackSelector";
import { NoriskPackDialog } from "./local-content/NoriskPackDialog";
import { NoriskPackPrefetch } from "../../NoriskChoice";
import { SyncModTile } from "./local-content/SyncModTile";
import { useProfileSyncMods } from "./local-content/useProfileSyncMods";
import { ContentGroupDivider } from "./local-content/ContentGroupDivider";
import { ContentGridSkeleton } from "./local-content/ContentGridSkeleton";
import { NoriskPackBar } from "./local-content/NoriskPackBar";
import { ownModulesLast, sortByPreviewRank } from "../../../../lib/pack-preview-order";
import { sortByRecentlyAdded } from "../../../../lib/recently-added";
import { ModConfigDialog } from "./local-content/ModConfigDialog";
import { CopyContentDialog } from "./local-content/CopyContentDialog";
import { syncModKey, syncModPlatform, type ProfileSyncPackMod } from "../../../../types/syncPacks";
import {
  filterSyncMods,
  gridEntryKeys,
  groupGridEntries,
  localItemKey,
  mergeGridEntries,
  type GridEntry,
} from "./local-content/contentGrid";

preloadIcons([
  "solar:magnifer-linear", "solar:filter-bold", "solar:sort-vertical-bold",
  "solar:alt-arrow-down-linear", "solar:refresh-bold", "solar:refresh-circle-bold",
  "solar:add-circle-bold", "solar:shield-check-bold", "solar:close-circle-linear",
  "solar:bolt-bold-duotone", "solar:menu-dots-bold", "solar:folder-linear",
  "solar:trash-bin-trash-linear", "solar:trash-bin-trash-bold", "solar:tag-linear",
  "solar:check-circle-bold", "solar:check-read-linear", "solar:arrow-up-bold",
  "solar:play-bold", "solar:pause-bold", "solar:volume-cross-bold",
  "solar:volume-cross-linear", "solar:volume-loud-linear", "solar:volume-loud-bold",
  "solar:box-bold", "solar:danger-triangle-bold", "solar:close-circle-bold",
  "solar:sort-from-top-to-bottom-bold", "solar:ruler-bold", "solar:list-bold", "solar:clock-circle-bold",
  "solar:hand-stars-bold", "solar:link-round-bold", "solar:copy-bold", "solar:copy-bold-duotone",
]);

const NRC_GROUP_ID = "norisk-pack";

type ContentManager<T extends LocalContentItem> = ReturnType<typeof useLocalContentManager<T>>;

type SortKey = "name" | "added" | "size" | "type" | "updates";
type FilterKey =
  | "all" | "enabled" | "disabled"
  | "hasUpdate" | "fromModpack" | "manuallyAdded" | "fromSyncPack" | "updatesPaused" | "noriskIssues";

interface LocalContentTabV3Props<T extends LocalContentItem> {
  profile: Profile;
  revision: number;
  contentType: LocalContentType;
  getDisplayFileName: (item: T) => string;
  itemTypeName: string;
  itemTypeNamePlural: string;
  addContentButtonText: string;
  emptyStateIconOverride?: string;
  onRefreshRequired?: () => void;
}

const SORT_OPTIONS: { value: SortKey; labelKey: string; icon: string }[] = [
  { value: "name",    labelKey: "profiles.v3.sort.name",          icon: "solar:sort-from-top-to-bottom-bold" },
  { value: "added",   labelKey: "profiles.v3.sort.recentlyAdded", icon: "solar:clock-circle-bold" },
  { value: "updates", labelKey: "profiles.v3.sort.updatesFirst",  icon: "solar:arrow-up-bold" },
  { value: "size",    labelKey: "profiles.v3.sort.size",          icon: "solar:ruler-bold" },
  { value: "type",    labelKey: "profiles.v3.sort.source",        icon: "solar:box-bold" },
];

interface FilterOption {
  value: FilterKey;
  labelKey: string;
  icon: string;
  separator?: boolean;
  nrcOnly?: boolean;
  syncOnly?: boolean;
}

const FILTER_OPTIONS: FilterOption[] = [
  { value: "all",           labelKey: "profiles.v3.filter.all",            icon: "solar:list-bold" },
  { value: "enabled",       labelKey: "profiles.v3.filter.enabled",        icon: "solar:check-circle-bold" },
  { value: "disabled",      labelKey: "profiles.v3.filter.disabled",       icon: "solar:close-circle-bold" },
  { value: "hasUpdate",     labelKey: "profiles.v3.filter.hasUpdate",      icon: "solar:arrow-up-bold",        separator: true },
  { value: "updatesPaused", labelKey: "profiles.v3.filter.updatesPaused",  icon: "solar:volume-cross-bold" },
  { value: "fromModpack",   labelKey: "profiles.v3.filter.fromModpack",    icon: "solar:box-bold",             separator: true },
  { value: "manuallyAdded", labelKey: "profiles.v3.filter.manuallyAdded",  icon: "solar:hand-stars-bold" },
  { value: "fromSyncPack",  labelKey: "profiles.v3.filter.fromSyncPack",   icon: "solar:link-round-bold",      syncOnly: true },
  { value: "noriskIssues",  labelKey: "profiles.v3.filter.noriskIssues",   icon: "solar:danger-triangle-bold", separator: true, nrcOnly: true },
];

export function LocalContentTabV3<T extends LocalContentItem>({
  profile,
  revision,
  contentType,
  getDisplayFileName,
  itemTypeName,
  itemTypeNamePlural,
  addContentButtonText,
  emptyStateIconOverride,
  onRefreshRequired,
}: LocalContentTabV3Props<T>) {
  const { t, i18n } = useTranslation();
  const typeInSentence = i18n.language.startsWith("de") ? itemTypeNamePlural : itemTypeNamePlural.toLowerCase();

  const manager = useLocalContentManager<T>({
    profile,
    contentType,
    getDisplayFileName,
    onRefreshRequired,
  });

  const sync = useProfileSyncMods(profile, contentType === "Mod");

  const accentColor = useThemeStore((s) => s.accentColor);
  const navigate = useNavigate();
  const { setActiveDropContentType, registerRefreshCallback, unregisterRefreshCallback } = useAppDragDropStore();

  const backendContentType = contentType as BackendContentType;

  const refreshContentRef = useRef(() => {});
  refreshContentRef.current = () => {
    void manager.fetchData(true);
    void sync.reload();
  };
  const refreshContent = useCallback(() => refreshContentRef.current(), []);
  useEffect(() => {
    if (!profile?.id) return;
    setActiveDropContentType(backendContentType);
    registerRefreshCallback(backendContentType, refreshContent);
    return () => {
      setActiveDropContentType(null);
      unregisterRefreshCallback(backendContentType);
    };
  }, [profile?.id, backendContentType, refreshContent, setActiveDropContentType, registerRefreshCallback, unregisterRefreshCallback]);

  const navigateToModDetail = useCallback((item: LocalContentItem) => {
    if (item.modrinth_info?.project_id) {
      navigate(`/mods/modrinth/${item.modrinth_info.project_id}`);
    } else if (item.curseforge_info?.project_id) {
      navigate(`/mods/curseforge/${item.curseforge_info.project_id}`);
    }
  }, [navigate]);

  const [sortBy, setSortBy] = useState<SortKey>("name");
  const [filter, setFilter] = useState<FilterKey>("all");
  const [scrollParent, setScrollParent] = useState<HTMLElement | null>(null);
  const [hoverMenuId, setHoverMenuId] = useState<string | null>(null);

  const versionOptions = useVersionOptions();
  const [switchingVersionFor, setSwitchingVersionFor] = useState<string | null>(null);
  const [batchProgress, setBatchProgress] = useState<{ current: number; total: number } | null>(null);
  const [configItem, setConfigItem] = useState<T | null>(null);
  const [isCopyDialogOpen, setIsCopyDialogOpen] = useState(false);

  const getItemPlatformAndProjectId = useCallback((item: LocalContentItem): { platform: ModPlatform | null; projectId: string | null } => {
    const plat = item.platform;
    if (plat === ModPlatform.Modrinth) return { platform: plat, projectId: item.modrinth_info?.project_id ?? null };
    if (plat === ModPlatform.CurseForge) return { platform: plat, projectId: item.curseforge_info?.project_id ?? null };
    if (item.modrinth_info?.project_id)  return { platform: ModPlatform.Modrinth,   projectId: item.modrinth_info.project_id };
    if (item.curseforge_info?.project_id) return { platform: ModPlatform.CurseForge, projectId: item.curseforge_info.project_id };
    return { platform: null, projectId: null };
  }, []);

  const handleOpenVersionDropdown = useCallback(async (item: LocalContentItem) => {
    const { platform, projectId } = getItemPlatformAndProjectId(item);
    await versionOptions.toggle(
      localItemKey(item),
      platform && projectId
        ? {
            platform,
            projectId,
            loaders: versionLoadersForContent(contentType, profile?.loader),
            gameVersions: profile?.game_version ? [profile.game_version] : undefined,
          }
        : null,
    );
  }, [contentType, getItemPlatformAndProjectId, profile, versionOptions]);

  const handleSwitchVersion = useCallback(async (owner: ContentManager<T>, item: T, newVersion: UnifiedVersion) => {
    versionOptions.close();
    setSwitchingVersionFor(item.filename);
    try {
      await owner.handleSwitchContentVersion(item, newVersion);
    } catch (err) {
      console.error("[V3] Failed to switch version:", err);
      toast.error(t("profiles.v3.versions.switchFailed"));
    } finally {
      setSwitchingVersionFor(null);
    }
  }, [t, versionOptions]);

  const isNrc = contentType === "NoRiskMod";
  const selectedPackId = profile?.selected_norisk_pack_id ?? null;

  const isVanillaModList = contentType === "Mod" && profile.loader === "vanilla";
  const showsNrcGroup = contentType === "Mod" && !isVanillaModList;
  const hasNrcPack = showsNrcGroup && !!selectedPackId;
  const nrcManager = useLocalContentManager<T>({
    profile: hasNrcPack ? profile : undefined,
    contentType: "NoRiskMod",
    getDisplayFileName,
  });

  const reloadInPlaceRef = useRef(() => {});
  reloadInPlaceRef.current = () => {
    void manager.fetchData(true, "stale_while_revalidate");
    if (hasNrcPack) void nrcManager.fetchData(true, "stale_while_revalidate");
    void sync.reload();
  };
  const shownRevision = useRef(revision);
  useEffect(() => {
    if (shownRevision.current === revision) return;
    shownRevision.current = revision;
    reloadInPlaceRef.current();
  }, [revision]);

  const runBatch = useCallback(async (enabled: boolean) => {
    const syncChanged = await sync.setHere(sync.selectedMods, enabled);
    sync.clearSelection();
    const nrcChanged = nrcManager.selectedItemIds.size > 0 ? await nrcManager.handleBatchSetEnabled(enabled) : 0;
    nrcManager.handleSelectAllToggle(false);

    const targets = manager.items.filter(
      (item) => manager.selectedItemIds.has(item.filename) && item.is_disabled === enabled,
    );
    let localChanged = 0;
    if (targets.length > 0) {
      setBatchProgress({ current: 0, total: targets.length });
      try {
        localChanged = await manager.handleBatchSetEnabled(enabled);
        setBatchProgress({ current: targets.length, total: targets.length });
      } finally {
        setBatchProgress(null);
      }
    }
    manager.handleSelectAllToggle(false);

    const changed = localChanged + syncChanged + nrcChanged;
    if (changed > 0) {
      toast.success(t(enabled ? "profiles.v3.batch.enabled" : "profiles.v3.batch.disabled", { count: changed }));
    }
  }, [manager, nrcManager, sync, t]);

  const handleBatchEnable = useCallback(() => runBatch(true), [runBatch]);
  const handleBatchDisable = useCallback(() => runBatch(false), [runBatch]);

  const batchUpdateChecksConfig = useMemo(() => {
    const selectedItems = Array.from(manager.selectedItemIds)
      .map(id => manager.items.find(i => i.filename === id))
      .filter((i): i is T => !!i && !!i.id);
    if (selectedItems.length === 0) return null;
    const activeCount = selectedItems.filter(i => (i.updates_enabled ?? true)).length;
    const pausedCount = selectedItems.length - activeCount;
    const shouldEnable = pausedCount >= activeCount;
    return { shouldEnable, count: selectedItems.length };
  }, [manager.selectedItemIds, manager.items]);

  const copyEntries = isCopyDialogOpen
    ? manager.items
        .filter((item) => manager.selectedItemIds.has(item.filename))
        .map((item) => ({
          id: item.id ?? null,
          path: item.path,
          name: getDisplayFileName(item as T),
          iconUrl: manager.getItemIcon(item),
          disabled: item.is_disabled,
        }))
    : [];

  const handleBatchToggleUpdateChecks = useCallback(async () => {
    if (!batchUpdateChecksConfig) return;
    await manager.handleBatchToggleSelectedUpdatesEnabled(batchUpdateChecksConfig.shouldEnable);
    manager.handleSelectAllToggle(false);
  }, [manager, batchUpdateChecksConfig]);

  const setNrcSearchQuery = nrcManager.setSearchQuery;
  useEffect(() => {
    setNrcSearchQuery(manager.searchQuery);
  }, [manager.searchQuery, setNrcSearchQuery]);

  const [isBlockedConfigLoaded, setIsBlockedConfigLoaded] = useState(false);
  useEffect(() => {
    if (profile?.selected_norisk_pack_id) {
      FeatureFlagsService.getBlockedModsConfig()
        .then(() => setIsBlockedConfigLoaded(true))
        .catch((err) => {
          console.error("[V3] Failed to load NoRisk blocked mods config:", err);
          setIsBlockedConfigLoaded(false);
        });
    } else {
      setIsBlockedConfigLoaded(false);
    }
  }, [profile?.selected_norisk_pack_id]);

  const filterAndSort = useCallback((owner: ContentManager<T>): T[] => {
    const hasUpdate = (item: LocalContentItem) => {
      const key = getUpdateIdentifier(item);
      return !!(key && owner.contentUpdates[key]);
    };
    let list = owner.filteredItems;

    switch (filter) {
      case "enabled":       list = list.filter(i => !i.is_disabled); break;
      case "disabled":      list = list.filter(i =>  i.is_disabled); break;
      case "hasUpdate":     list = list.filter(hasUpdate); break;
      case "fromModpack":   list = list.filter(i => !!i.modpack_origin); break;
      case "manuallyAdded": list = list.filter(i => !i.modpack_origin && !i.norisk_info); break;
      case "fromSyncPack":  list = []; break;
      case "updatesPaused": list = list.filter(i => i.updates_enabled === false); break;
      case "noriskIssues":  list = list.filter(i => {
        if (!isBlockedConfigLoaded) return false;
        const status = FeatureFlagsService.getModNoRiskStatus(
          i.filename,
          i.modrinth_info?.project_id || i.curseforge_info?.project_id,
          i.modrinth_info?.version_id || (i.curseforge_info as any)?.file_id,
        );
        return status === "blocked" || status === "warning";
      }); break;
    }

    if (sortBy === "added") return sortByRecentlyAdded(list);

    const sorted = [...list];
    switch (sortBy) {
      case "name":
        sorted.sort((a, b) => getDisplayFileName(a).localeCompare(getDisplayFileName(b)));
        break;
      case "size":
        sorted.sort((a, b) => (b.file_size ?? 0) - (a.file_size ?? 0));
        break;
      case "type":
        sorted.sort((a, b) => owner.getItemPlatformDisplayName(a).localeCompare(owner.getItemPlatformDisplayName(b)));
        break;
      case "updates":
        sorted.sort((a, b) => {
          const ua = hasUpdate(a) ? 1 : 0;
          const ub = hasUpdate(b) ? 1 : 0;
          if (ua !== ub) return ub - ua;
          return getDisplayFileName(a).localeCompare(getDisplayFileName(b));
        });
        break;
    }
    return sorted;
  }, [filter, sortBy, getDisplayFileName, isBlockedConfigLoaded]);

  const visibleItems = useMemo(
    () => filterAndSort(manager),
    [filterAndSort, manager.filteredItems, manager.contentUpdates, manager.getItemPlatformDisplayName],
  );
  const nrcItems = useMemo(
    () => (hasNrcPack ? ownModulesLast(filterAndSort(nrcManager), getDisplayFileName) : []),
    [filterAndSort, getDisplayFileName, hasNrcPack, nrcManager.filteredItems, nrcManager.contentUpdates, nrcManager.getItemPlatformDisplayName],
  );

  const canBrowse = contentType !== "NoRiskMod";
  const [isBrowseSheetOpen, setBrowseSheetOpen] = useState(false);
  const handleAddClick = useCallback(() => {
    setBrowseSheetOpen(true);
  }, []);
  const handleBrowseSheetClose = useCallback(() => {
    setBrowseSheetOpen(false);
    refreshContent();
  }, [refreshContent]);

  const visibleSyncMods = useMemo(
    () => filterSyncMods(sync.mods, filter, manager.searchQuery),
    [filter, manager.searchQuery, sync.mods],
  );

  const gridEntries = useMemo(
    () => mergeGridEntries(visibleItems, visibleSyncMods, sortBy === "name" ? getDisplayFileName : null),
    [visibleItems, visibleSyncMods, sortBy, getDisplayFileName],
  );

  const grouped = sync.mods.length > 0 || contentType === "Mod";
  const [collapsedGroups, setCollapsedGroups] = useState<Set<string>>(() => new Set([NRC_GROUP_ID]));
  const [nrcDialogOpen, setNrcDialogOpen] = useState(false);

  const toggleGroup = useCallback((id: string) => {
    setCollapsedGroups((current) => {
      const next = new Set(current);
      if (!next.delete(id)) next.add(id);
      return next;
    });
  }, []);

  const entryKeys = useMemo(() => gridEntryKeys(gridEntries), [gridEntries]);
  const entryGroups = useMemo(
    () => groupGridEntries(gridEntries, t("profiles.v3.groups.profile")),
    [gridEntries, t],
  );

  const syncVersionPicker = (entry: ProfileSyncPackMod) => {
    const key = syncModKey(entry);
    const platform = syncModPlatform(entry);
    return {
      open: versionOptions.openKey === key,
      versions: versionOptions.versionsFor(key),
      loading: versionOptions.loadingFor(key),
      error: versionOptions.errorFor(key),
      onClose: versionOptions.close,
      onOpen: () => void versionOptions.toggle(
        key,
        platform && entry.project_id
          ? { platform, projectId: entry.project_id, loaders: [profile.loader], gameVersions: [profile.game_version] }
          : null,
      ),
    };
  };

  const sortDropdownOptions: DropdownOption[] = useMemo(
    () => SORT_OPTIONS.map(o => ({ value: o.value, label: t(o.labelKey), icon: o.icon })),
    [t],
  );
  const filterDropdownOptions: DropdownOption[] = useMemo(
    () => FILTER_OPTIONS
      .filter(opt => !opt.nrcOnly || isBlockedConfigLoaded)
      .filter(opt => !opt.syncOnly || sync.mods.length > 0)
      .map(o => ({ value: o.value, label: t(o.labelKey), icon: o.icon, separator: o.separator })),
    [t, isBlockedConfigLoaded, sync.mods.length],
  );

  const isWaitingForContent = !sync.ready || (manager.isLoading && gridEntries.length === 0);

  const clearSelectionRef = useRef(() => {});
  clearSelectionRef.current = () => {
    manager.handleSelectAllToggle(false);
    nrcManager.handleSelectAllToggle(false);
    sync.clearSelection();
  };
  const nrcSelectionCount = nrcManager.selectedItemIds.size;
  const selectionCount = manager.selectedItemIds.size + sync.selection.size + nrcSelectionCount;
  const nrcScope = nrcSelectionCount > 0;
  const hasOwnSelection = manager.selectedItemIds.size + sync.selection.size > 0;
  useEffect(() => {
    if (sync.selection.size > 0) nrcManager.setSelectedItemIds(new Set());
  }, [sync.selection.size, nrcManager.setSelectedItemIds]);
  const toggleTileSelection = (owner: ContentManager<T>, filename: string) => {
    const isNrcTile = owner === nrcManager;
    if (isNrcTile && hasOwnSelection) {
      manager.handleSelectAllToggle(false);
      sync.clearSelection();
    }
    if (!isNrcTile && nrcScope) nrcManager.handleSelectAllToggle(false);
    owner.handleItemSelectionChange(filename, !owner.selectedItemIds.has(filename));
  };
  const hasSelection = selectionCount > 0;
  useEffect(() => {
    if (!hasSelection) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") clearSelectionRef.current();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [hasSelection]);

  const allSelected = nrcScope
    ? nrcManager.areAllFilteredSelected
    : manager.areAllFilteredSelected && visibleSyncMods.every((entry) => sync.selection.has(syncModKey(entry)));
  const selectAllUndo = useSelectAllUndo(
    allSelected,
    () => ({ local: new Set(manager.selectedItemIds), synced: new Set(sync.selection), nrc: new Set(nrcManager.selectedItemIds) }),
    (previous) => {
      manager.setSelectedItemIds(previous.local);
      sync.setSelection(previous.synced);
      nrcManager.setSelectedItemIds(previous.nrc);
    },
    () => {
      if (nrcScope) return nrcManager.handleSelectAllToggle(true);
      manager.handleSelectAllToggle(true);
      sync.selectAll(visibleSyncMods);
    },
  );

  const batchBusy = manager.isBatchToggling || !!batchProgress;
  const toggleActions: FABActionConfig[] = [
    { icon: "solar:play-bold",  label: t("profiles.v3.fab.enable"),  onClick: handleBatchEnable,  disabled: batchBusy },
    { icon: "solar:pause-bold", label: t("profiles.v3.fab.disable"), onClick: handleBatchDisable, disabled: batchBusy },
  ];
  const fabActions: FABActionConfig[] = nrcScope ? toggleActions : [
    ...toggleActions,
    ...(batchUpdateChecksConfig ? [{
      icon: batchUpdateChecksConfig.shouldEnable ? "solar:volume-loud-bold" : "solar:volume-cross-bold",
      label: t(batchUpdateChecksConfig.shouldEnable ? "profiles.v3.fab.resumeChecks" : "profiles.v3.fab.muteChecks"),
      onClick: handleBatchToggleUpdateChecks,
    } as FABActionConfig] : []),
    ...(contentType !== "NoRiskMod" ? [{
      icon: "solar:copy-bold",
      label: t("profiles.v3.fab.copy"),
      onClick: () => setIsCopyDialogOpen(true),
      disabled: manager.selectedItemIds.size === 0 || sync.selection.size > 0,
    } as FABActionConfig] : []),
    {
      icon: "solar:trash-bin-trash-bold",
      label: manager.isBatchDeleting ? "…" : t("profiles.v3.fab.delete"),
      tone: "danger",
      onClick: manager.handleBatchDeleteSelected,
      disabled: manager.isBatchDeleting || sync.selection.size > 0,
    },
  ];

  const toolbarActions: ContentActionButton[] = [
    ...(manager.undoableUpdateCount > 0 ? [{
      id: "undo-update",
      label: manager.updatableContentCount > 0
        ? undefined
        : `${t("profiles.v3.toolbar.undoUpdate")} (${manager.undoableUpdateCount})`,
      icon: "solar:undo-left-bold",
      variant: "text" as const,
      disabled: manager.isUndoingUpdate || manager.isUpdatingAll || manager.itemsBeingUpdated.size > 0,
      loading: manager.isUndoingUpdate,
      tooltip: t("profiles.v3.toolbar.undoUpdateTitle"),
      onClick: manager.handleUndoLastUpdate,
    }] : []),
    {
      id: "refresh",
      icon: "solar:refresh-bold",
      variant: "text" as const,
      disabled: manager.isAnyTaskRunning,
      loading: manager.isAnyTaskRunning,
      tooltip: t("profiles.v3.toolbar.refresh"),
      onClick: () => {
        manager.fetchData(false);
        void sync.reload();
      },
    },
    ...(canBrowse ? [{
      id: "add",
      label: addContentButtonText,
      icon: "solar:add-circle-bold",
      variant: "highlight" as const,
      tooltip: addContentButtonText,
      onClick: handleAddClick,
    }] : []),
  ];

  const renderGridEntry = (gridEntry: GridEntry<T>) => {
    if (gridEntry.kind === "sync") {
      const entry = gridEntry.entry;
      const { platform, project_id: projectId } = entry;
      return (
        <SyncModTile
          entry={entry}
          sync={sync}
          mcVersion={profile.game_version}
          selectMode={hasSelection}
          versionPicker={syncVersionPicker(entry)}
          menuOpen={hoverMenuId === syncModKey(entry)}
          onMenuToggle={(open) => setHoverMenuId(open ? syncModKey(entry) : null)}
          onNameClick={platform && projectId ? () => navigate(`/mods/${platform}/${projectId}`) : undefined}
        />
      );
    }
    return renderLocalTile(gridEntry.item, manager);
  };

  const renderLocalTile = (item: T, owner: ContentManager<T>) => {
    const key = localItemKey(item);
    const updateKey = getUpdateIdentifier(item);
    const updateAvailable = updateKey ? owner.contentUpdates[updateKey] ?? null : null;
    const noRiskStatus = isBlockedConfigLoaded
      ? FeatureFlagsService.getModNoRiskStatus(
          item.filename,
          item.modrinth_info?.project_id || item.curseforge_info?.project_id,
          item.modrinth_info?.version_id || (item.curseforge_info as any)?.file_id,
        )
      : null;
    return (
      <ContentTile
        item={item}
        displayName={getDisplayFileName(item)}
        iconUrl={owner.getItemIcon(item)}
        platformLabel={owner.getItemPlatformDisplayName(item)}
        busy={owner.itemBeingToggled === item.filename || owner.itemBeingDeleted === item.filename}
        onToggle={() => owner.handleToggleItemEnabled(item)}
        onDelete={() => owner.handleDeleteItem(item)}
        onOpenFolder={() => owner.handleOpenItemFolder(item)}
        onConfigure={contentType === "Mod" || contentType === "NoRiskMod" ? () => setConfigItem(item) : undefined}
        onNameClick={(item.modrinth_info?.project_id || item.curseforge_info?.project_id) ? () => navigateToModDetail(item) : undefined}
        menuOpen={hoverMenuId === item.filename}
        onMenuToggle={(open) => setHoverMenuId(open ? item.filename : null)}
        selectMode={hasSelection}
        isSelected={owner.selectedItemIds.has(item.filename)}
        onToggleSelection={() => toggleTileSelection(owner, item.filename)}
        onToggleUpdateChecks={item.id ? () => owner.handleToggleItemUpdatesEnabled(item) : undefined}
        onQuickUpdate={updateAvailable
          ? () => owner.handleUpdateContentItem(item, updateAvailable)
          : undefined}
        quickUpdateDisabled={!!updateAvailable && (() => {
          const isFromModPack = !!item.modpack_origin;
          return isFromModPack
            ? item.updates_enabled !== true
            : item.updates_enabled === false;
        })()}
        quickUpdateTooltip={updateAvailable
          ? (
            <div className="max-w-xs text-left">
              <ModUpdateText
                isFromModPack={!!item.modpack_origin}
                updateVersion={updateAvailable}
                currentVersion={(item.modrinth_info as any)?.version_number || (item.curseforge_info as any)?.version_number}
                modpackOrigin={item.modpack_origin}
                updatesEnabled={item.updates_enabled}
              />
            </div>
          )
          : undefined}
        isQuickUpdating={owner.itemsBeingUpdated.has(item.filename)}
        noRiskStatus={noRiskStatus}
        overridesPack={(() => {
          const projectId = item.modrinth_info?.project_id || item.curseforge_info?.project_id;
          return projectId && !item.is_disabled ? sync.overriddenPackByProject.get(projectId) : undefined;
        })()}
        versionDropdownOpen={versionOptions.openKey === key}
        availableVersions={versionOptions.versionsFor(key)}
        isLoadingVersions={versionOptions.loadingFor(key)}
        versionError={versionOptions.errorFor(key)}
        onVersionClick={() => handleOpenVersionDropdown(item)}
        onSwitchVersion={(v) => handleSwitchVersion(owner, item, v)}
        isSwitchingVersion={switchingVersionFor === item.filename}
      />
    );
  };

  const isNrcGroupCollapsed = collapsedGroups.has(NRC_GROUP_ID) && !manager.searchQuery.trim();
  const nrcPreviewIcons = sortByPreviewRank(nrcItems, getDisplayFileName).map((item) => nrcManager.getItemIcon(item));
  const vanillaHint = isVanillaModList && (
    <div className="flex h-10 items-center gap-2 px-1">
      <Icon icon="solar:info-circle-linear" className="h-4 w-4 flex-shrink-0 text-white/40" />
      <span className="truncate font-minecraft text-xs text-white/40">{t("profiles.v3.noriskPack.vanilla")}</span>
    </div>
  );
  const nrcGroup = vanillaHint || showsNrcGroup && (
    <div>
      <NoriskPackBar
        iconUrls={nrcPreviewIcons}
        packSelected={hasNrcPack}
        loading={hasNrcPack && nrcManager.isLoading && nrcItems.length === 0}
        count={nrcItems.length}
        onToggle={() => toggleGroup(NRC_GROUP_ID)}
        collapsed={isNrcGroupCollapsed}
        emptyLabel={t("profiles.v3.noriskPack.unsupported", { version: profile.game_version })}
        trailing={
          <button
            type="button"
            onClick={() => setNrcDialogOpen(true)}
            className="flex items-center gap-1.5 rounded-md px-2 py-1 font-minecraft text-xs text-white/50 transition-colors hover:bg-white/5 hover:text-white"
          >
            <Icon icon="solar:pen-linear" className="h-3.5 w-3.5" />
            {t("profiles.v3.noriskPack.change")}
          </button>
        }
      />
      {!isNrcGroupCollapsed && nrcItems.length > 0 && (
        <div className="mt-3 grid grid-cols-1 lg:grid-cols-2 gap-3">
          {nrcItems.map((item) => (
            <div key={localItemKey(item)}>{renderLocalTile(item, nrcManager)}</div>
          ))}
        </div>
      )}
      <NoriskPackPrefetch minecraftVersion={profile.game_version} loader={profile.loader} />
      {nrcDialogOpen && (
        <NoriskPackDialog profile={profile} onClose={() => setNrcDialogOpen(false)} onChanged={onRefreshRequired} />
      )}
    </div>
  );

  return (
    <div className="flex flex-col min-h-0 flex-1 relative">
      <div className="flex items-center gap-3 px-5 py-2.5 border-b border-white/10 flex-shrink-0 bg-black/20 sticky top-0 z-10">
        <SearchWithFilters
          searchValue={manager.searchQuery}
          onSearchChange={manager.setSearchQuery}
          placeholder={t("profiles.v3.toolbar.searchPlaceholder", { type: typeInSentence })}
          sortOptions={sortDropdownOptions}
          sortValue={sortBy}
          onSortChange={(v) => setSortBy(v as SortKey)}
          filterOptions={filterDropdownOptions}
          filterValue={filter}
          onFilterChange={(v) => setFilter(v as FilterKey)}
          dropdownSize="sm"
          compact
          className="flex-1 min-w-0"
        />

        {isNrc && (
          <NoriskPackSelector profile={profile} onChanged={onRefreshRequired} />
        )}

        {manager.contentUpdateError && (
          <Tooltip content={manager.contentUpdateError}>
            <div className="h-9 px-3 rounded-lg bg-red-600/20 border border-red-500/30 text-white flex items-center gap-2 font-smallcaps text-base">
              <Icon icon="solar:danger-triangle-bold" className="w-4 h-4" />
              <span style={{ transform: 'translateY(-0.075em)' }}>{t("profiles.v3.toolbar.checkFailed")}</span>
            </div>
          </Tooltip>
        )}

        <UpdateAllButton
          count={manager.updatableContentCount}
          updating={manager.isUpdatingAll}
          disabled={manager.isCheckingUpdates}
          onClick={manager.handleUpdateAllAvailableContent}
        />

        <ContentActionButtons actions={toolbarActions} size="sm" />
      </div>

      <div
        ref={setScrollParent}
        className={`flex-1 min-h-0 overflow-y-auto p-5 ${hasSelection ? "pb-24" : ""}`}
      >
        {manager.error && (
          <div className="mb-4 flex items-start gap-3 p-3 rounded-lg border border-rose-400/30 bg-rose-500/10">
            <Icon icon="solar:danger-triangle-bold" className="w-5 h-5 text-rose-300 flex-shrink-0 mt-0.5" />
            <div className="flex-1 min-w-0 text-xs font-minecraft text-rose-100 break-words">
              {manager.error}
            </div>
            <button
              onClick={() => manager.fetchData(true)}
              className="flex-shrink-0 h-7 px-2 rounded-md text-[10px] font-minecraft uppercase tracking-wider text-rose-100 hover:bg-rose-500/20 transition-colors"
              title={t("profiles.v3.content.retry")}
            >
              {t("profiles.v3.content.retry")}
            </button>
          </div>
        )}
        {isNrc && !selectedPackId ? (
          <EmptyStateV3
            icon="solar:shield-check-bold-duotone"
            title={t("profiles.v3.content.noPackTitle")}
            hint={t("profiles.v3.content.noPackHint")}
          />
        ) : isWaitingForContent ? (
          <div className="space-y-4">
            {nrcGroup}
            <ContentGridSkeleton />
          </div>
        ) : gridEntries.length === 0 && contentType !== "Mod" ? (
          <EmptyStateV3
            icon={emptyStateIconOverride ?? "solar:widget-bold-duotone"}
            title={manager.searchQuery
              ? t("profiles.v3.content.noMatch", { type: typeInSentence, query: manager.searchQuery })
              : t("profiles.v3.content.noItems", { type: typeInSentence })}
            hint={canBrowse
              ? t("profiles.v3.content.emptyHint", { cta: addContentButtonText, type: typeInSentence })
              : undefined}
          />
        ) : (
          grouped ? (
            <div className="space-y-4">
              {nrcGroup}
              {entryGroups.map((group) => {
                const isCollapsed = collapsedGroups.has(group.id);
                return (
                  <div key={group.id}>
                    <ContentGroupDivider
                      label={group.label}
                      count={group.entries.length}
                      packId={group.packId}
                      packIcon={group.packIcon}
                      collapsed={isCollapsed}
                      onToggle={() => toggleGroup(group.id)}
                      onOpen={group.packId ? () => sync.openPack(group.packId!) : undefined}
                      openLabel={t("profiles.v3.groups.openPack")}
                      tag={group.packId ? t("profiles.v3.groups.syncPackTag") : undefined}
                    />
                    {!isCollapsed && (
                      <div className="mt-2 grid grid-cols-1 lg:grid-cols-2 gap-3">
                        {group.entries.map((gridEntry) => (
                          <div key={entryKeys.get(gridEntry)}>{renderGridEntry(gridEntry)}</div>
                        ))}
                      </div>
                    )}
                  </div>
                );
              })}
              {gridEntries.length === 0 && (
                <div>
                  <ContentGroupDivider
                    label={t("profiles.v3.groups.profile")}
                    count={0}
                    collapsed={false}
                    onToggle={() => {}}
                  />
                  <button
                    onClick={handleAddClick}
                    className="mt-2 flex w-full items-center justify-center gap-2 rounded-lg border border-dashed border-white/10 py-4 font-minecraft text-xs text-white/40 transition-colors hover:border-white/25 hover:text-white/70"
                  >
                    <Icon icon="solar:add-circle-bold" className="h-4 w-4" />
                    {t("profiles.v3.content.emptyHint", { cta: addContentButtonText, type: typeInSentence })}
                  </button>
                </div>
              )}
            </div>
          ) : (
          <VirtuosoGrid
            data={gridEntries}
            customScrollParent={scrollParent ?? undefined}
            listClassName="grid grid-cols-1 lg:grid-cols-2 gap-3"
            computeItemKey={(index, gridEntry) => `${index}:${entryKeys.get(gridEntry)}`}
            itemContent={(_, gridEntry) => renderGridEntry(gridEntry)}
          />
          )
        )}
      </div>

      <FloatingActionBar
        visible={hasSelection || !!batchProgress}
        count={selectionCount}
        totalCount={nrcScope ? nrcItems.length : visibleItems.length + visibleSyncMods.length}
        accent={accentColor.value}
        allSelected={allSelected}
        onSelectAll={selectAllUndo.onSelectAll}
        onRestore={selectAllUndo.onRestore}
        onClear={() => clearSelectionRef.current()}
        batchProgress={batchProgress}
        actions={fabActions}
      />

      <BrowseContentSideSheetV3
        open={isBrowseSheetOpen}
        profile={profile}
        contentType={contentType}
        onClose={handleBrowseSheetClose}
        onInstallSuccess={refreshContent}
      />

      {sync.confirmDialog}

      {configItem && (
        <ModConfigDialog
          profileId={profile.id}
          modName={getDisplayFileName(configItem)}
          modPath={configItem.path}
          onClose={() => setConfigItem(null)}
        />
      )}

      {isCopyDialogOpen && profile && (
        <CopyContentDialog
          sourceProfile={profile}
          contentType={contentType}
          typeNamePlural={itemTypeNamePlural}
          items={copyEntries}
          onClose={() => setIsCopyDialogOpen(false)}
          onCopied={() => {
            setIsCopyDialogOpen(false);
            manager.handleSelectAllToggle(false);
          }}
        />
      )}

      <ConfirmDeleteDialog
        isOpen={manager.isConfirmDeleteDialogOpen}
        itemName={
          manager.itemToDeleteForDialog
            ? getDisplayFileName(manager.itemToDeleteForDialog as T)
            : `${manager.selectedItemIds.size} ${manager.selectedItemIds.size === 1 ? itemTypeName : itemTypeNamePlural}`
        }
        onClose={manager.handleCloseDeleteDialog}
        onConfirm={manager.handleConfirmDeletion}
        isDeleting={manager.isDialogActionLoading}
        title={
          manager.itemToDeleteForDialog
            ? t("content.delete_item_title", { name: getDisplayFileName(manager.itemToDeleteForDialog as T) })
            : t("content.delete_selected_title", { itemType: itemTypeNamePlural })
        }
      />
    </div>
  );
}
