import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  browseCapes,
  downloadTemplateAndOpenExplorer,
  equipCape,
  getPlayerCapes,
  getOwnedCapesList,
  unequipCape,
} from "../../services/cape-service";
import type {
  BrowseCapesOptions,
  CapesBrowseResponse,
  CosmeticCape,
  GetPlayerCapesPayloadOptions,
  PaginationInfo,
} from "../../types/noriskCapes";
import { CapeList, type CapeSelection } from "./CapeList";
import { CapePanel } from "./CapePanel";
import { useEquippedCosmetics } from "../../hooks/useEquippedCosmetics";
import { getEquippedCosmetics } from "../../services/cosmetic-equip-service";
import { RailPanel } from "../ads/AdRail";
import { NO_CAPE_ID, NO_CAPE_SELECTION, createNoCapePlaceholder } from "./noCape";
import type { CapeFiltersData } from "./CapeFilters";
import { Icon } from "@iconify/react";
import { open } from "@tauri-apps/plugin-dialog";
import { convertFileSrc } from "@tauri-apps/api/core";
import { useMinecraftAuthStore } from "../../store/minecraft-auth-store";
import { SearchWithFilters } from "../ui/SearchWithFilters";
import { EmptyState } from "../ui/EmptyState";
import { Button } from "../ui/buttons/Button";
import { useThemeStore } from "../../store/useThemeStore";
import { useCapeFavoritesStore } from "../../store/useCapeFavoritesStore";
import { useVanillaCapeStore } from "../../store/useVanillaCapeStore";
import type { VanillaCape } from "../../types/vanillaCapes";
import { useGlobalModal } from "../../hooks/useGlobalModal";
import { preloadIcons } from "../../lib/icon-utils";
import { deleteCape, checkIsModerator, getCapeImageUrl, preloadCapeImages } from "../../services/cape-service";
import { toast } from "react-hot-toast";
import { UploadCapeModal } from "./UploadCapeModal";
import { ConfirmDeletionModal } from "./ConfirmDeletionModal";
import { CapeGuidelinesModal } from "./CapeGuidelinesModal";
import { isCapeInReview } from "../../utils/cape-error-translations";
import { translateApiError } from "../../utils/nrc-error-translations";
import { isExperimentalMode } from "../../services/launcher-config-service";

const PAGE_SIZE = 100;

const pageOf = (page: number, response: CapesBrowseResponse): PaginationInfo => ({
  currentPage: page,
  pageSize: PAGE_SIZE,
  totalItems: page * PAGE_SIZE + response.capes.length,
  totalPages: response.nextCursor ? page + 2 : page + 1,
});



export function CapeBrowser(): JSX.Element {
  const { t } = useTranslation();
  // Separate state for ALL capes and MY CAPES
  const [allCapes, setAllCapes] = useState<CosmeticCape[]>([]);
  const [myCapes, setMyCapes] = useState<CosmeticCape[]>([]);
  const [loadMoreFailed, setLoadMoreFailed] = useState(false);
  const [allPagination, setAllPagination] = useState<PaginationInfo | null>(null);
  const [myPagination, setMyPagination] = useState<PaginationInfo | null>(null);
  // Separate loading states for ALL and MY CAPES
  const [isLoadingAll, setIsLoadingAll] = useState(false);
  const [isLoadingMy, setIsLoadingMy] = useState(false);
  const [isFetchingMoreAll, setIsFetchingMoreAll] = useState(false);
  const [isFetchingMoreMy, setIsFetchingMoreMy] = useState(false);
  const [isEquippingCapeId, setIsEquippingCapeId] = useState<string | null>(
    null,
  );
  const [currentPage, setCurrentPage] = useState(0);
  const [selectedCape, setSelectedCape] = useState<CapeSelection | null>(null);
  const [filters, setFilters] = useState<CapeFiltersData>({
    sortBy: "",
    timeFrame: "",
    showOwnedOnly: false,
    showFavoritesOnly: false,
    showVanillaOnly: false,
  });
  const [searchQuery, setSearchQuery] = useState<string>("");
  const [isExperimental, setIsExperimental] = useState(false);
  const [isModerator, setIsModerator] = useState(false);

  useEffect(() => {
    isExperimentalMode().then(setIsExperimental).catch(() => {});
  }, []);

  // Helper functions to get correct setters based on current filter
  const getCapesSetter = (showOwnedOnly: boolean) =>
    showOwnedOnly ? setMyCapes : setAllCapes;
  const getPaginationSetter = (showOwnedOnly: boolean) =>
    showOwnedOnly ? setMyPagination : setAllPagination;

  const accentColor = useThemeStore((state) => state.accentColor);
  const { favoriteCapeIds } = useCapeFavoritesStore();
  const { ownedCapes: vanillaCapes, isLoading: isLoadingVanilla, loadFailed: vanillaLoadFailed, fetchOwnedCapes, equippedCape } = useVanillaCapeStore();

  // Computed loading states based on current filter or search
  const isLoading = useMemo(() => {
    // When searching, always use all loading state
    if (searchQuery && searchQuery.trim() !== "") {
      return isLoadingAll;
    }
    if (filters.showVanillaOnly) {
      return isLoadingVanilla;
    }
    return filters.showOwnedOnly ? isLoadingMy : isLoadingAll;
  }, [filters.showOwnedOnly, filters.showVanillaOnly, isLoadingMy, isLoadingAll, isLoadingVanilla, searchQuery]);

  const isFetchingMore = useMemo(() => {
    // When searching, always use all fetching state
    if (searchQuery && searchQuery.trim() !== "") {
      return isFetchingMoreAll;
    }
    if (filters.showVanillaOnly) {
      return false; // Vanilla capes don't have pagination
    }
    return filters.showOwnedOnly ? isFetchingMoreMy : isFetchingMoreAll;
  }, [filters.showOwnedOnly, filters.showVanillaOnly, isFetchingMoreMy, isFetchingMoreAll, searchQuery]);

  // Computed equipped cape ID based on current tab
  const { activeAccount } = useMinecraftAuthStore();
  const { customCapeHash } = useEquippedCosmetics(activeAccount?.id);
  const [equippedNoriskOverride, setEquippedNoriskOverride] = useState<string | null | undefined>(undefined);

  const equippedCapeId = useMemo(() => {
    const noriskCapeHash = equippedNoriskOverride !== undefined ? equippedNoriskOverride : customCapeHash;
    if (filters.showVanillaOnly) {
      return noriskCapeHash ? null : equippedCape?.id || NO_CAPE_ID;
    }
    return noriskCapeHash || NO_CAPE_ID;
  }, [filters.showVanillaOnly, equippedCape, equippedNoriskOverride, customCapeHash]);

  const panelSelection = useMemo<CapeSelection | null>(() => {
    if (selectedCape) return selectedCape;
    if (filters.showVanillaOnly || !equippedCapeId || equippedCapeId === NO_CAPE_ID) return null;
    return { capeId: equippedCapeId, capeUrl: getCapeImageUrl(equippedCapeId, isExperimental), uses: null };
  }, [selectedCape, filters.showVanillaOnly, equippedCapeId, isExperimental]);

  useEffect(() => {
    preloadCapeImages(allCapes.map((cape) => cape._id), isExperimental);
  }, [allCapes, isExperimental]);

  const { showModal, hideModal } = useGlobalModal();

  // Computed current data based on filter
  const capesData = useMemo(() => {
    // For vanilla capes, filter by search query if present
    if (filters.showVanillaOnly) {
      let filteredCapes = vanillaCapes;

      if (searchQuery && searchQuery.trim() !== "") {
        const query = searchQuery.trim().toLowerCase();
        filteredCapes = vanillaCapes.filter(cape =>
          cape.name.toLowerCase().includes(query)
        );
      }

      // Add "No Cape" option at the beginning
      const hasEquippedCape = vanillaCapes.some(cape => cape.equipped);
      const noCapeOption: VanillaCape = {
        id: NO_CAPE_ID,
        name: t('capes.noCape'),
        description: t('capes.removeEquippedCape'),
        url: "", // Empty URL for no cape
        equipped: !hasEquippedCape, // Equipped if no other cape is equipped
        category: "special",
        active: !hasEquippedCape, // Active if no other cape is equipped
      };

      return [noCapeOption, ...filteredCapes];
    }

    // When searching NoRisk capes, always show search results from allCapes
    if (searchQuery && searchQuery.trim() !== "") {
      return allCapes;
    }

    // For favorites, let CapeList handle the filtering - just provide all available capes
    if (filters.showOwnedOnly) {
      return myCapes;
    }

    if (filters.showFavoritesOnly) {
      return allCapes;
    }
    return [createNoCapePlaceholder(), ...allCapes];
  }, [filters.showOwnedOnly, filters.showFavoritesOnly, filters.showVanillaOnly, myCapes, allCapes, vanillaCapes, favoriteCapeIds, searchQuery]); // Add searchQuery to trigger re-render when search changes

  const paginationInfo = useMemo(() => {
    // When searching, always use allPagination for search results
    if (searchQuery && searchQuery.trim() !== "") {
      return allPagination;
    }
    if (filters.showFavoritesOnly || filters.showVanillaOnly) {
      return null; // Favorites and vanilla capes don't need pagination
    }
    return filters.showOwnedOnly ? myPagination : allPagination;
  }, [filters.showOwnedOnly, filters.showFavoritesOnly, filters.showVanillaOnly, myPagination, allPagination, searchQuery]);

  // Filter options for SearchWithFilters
  const sortOptions = [
    { value: "mostUsed", label: t('capes.mostUsed'), icon: "solar:heart-bold" },
    { value: "newest", label: t('capes.newest'), icon: "solar:sort-by-time-linear" },
    { value: "oldest", label: t('capes.oldest'), icon: "mdi:arrow-up-bold-circle-outline" },
  ];

  const filterOptions = [
    { value: "", label: t('capes.allTime'), icon: "solar:calendar-mark-linear" },
    { value: "weekly", label: t('capes.weekly'), icon: "mdi:calendar-week-outline" },
    { value: "monthly", label: t('capes.monthly'), icon: "solar:calendar-date-linear" },
  ];



  // Helper function to format and translate error messages
  const formatErrorMessage = (error: unknown): string => {
    return translateApiError(error, t('common.unknownError'));
  };

  // Helper function to determine if error is a warning (cape in review)
  const isWarningMessage = (error: unknown): boolean => {
    const key = (error as any)?.translatable_key as string | undefined;
    if (key) return key.includes("in_review");
    const raw = typeof error === "string" ? error : (error as any)?.message ?? "";
    return isCapeInReview(raw);
  };


  const isLoadingRef = useRef(false);
  const nextCursorRef = useRef<string | null>(null);

  useEffect(() => {
    if (!activeAccount) return;
    checkIsModerator().then(setIsModerator).catch(() => setIsModerator(false));
  }, [activeAccount]);

  useEffect(() => {
    preloadIcons(["solar:add-square-bold-duotone"]);
  }, []);

  // Initial load for ALL capes
  useEffect(() => {
    const loadAllCapes = async () => {
      if (allCapes.length > 0 || isLoadingAll) return;

      try {
        setIsLoadingAll(true);
        const browseOptions: BrowseCapesOptions = {
          limit: PAGE_SIZE,
          sort_by: undefined,
          time_frame: undefined,
        };
        const response = await browseCapes(browseOptions);
        nextCursorRef.current = response.nextCursor;
        setAllCapes(response.capes);
        setAllPagination(pageOf(0, response));
      } catch (error) {
        console.error("Failed to load ALL capes:", error);
      } finally {
        setIsLoadingAll(false);
      }
    };

    loadAllCapes();
  }, []); // Only run once on mount

  // Load MY capes when account becomes available (using owned/list endpoint for review states)
  useEffect(() => {
    const loadMyCapes = async () => {
      if (!activeAccount || myCapes.length > 0 || isLoadingMy) return;

      try {
        setIsLoadingMy(true);
        const response = await getOwnedCapesList();
        const accepted = response.ACCEPTED || [];
        const inReview = response.IN_REVIEW || [];
        const denied = response.DENIED || [];
        const allOwned = [...accepted, ...inReview, ...denied];
        setMyCapes(allOwned);
        setMyPagination({
          currentPage: 0,
          pageSize: allOwned.length,
          totalItems: allOwned.length,
          totalPages: 1,
        });
      } catch (error) {
        console.error("Failed to load MY capes via owned/list, falling back to getPlayerCapes:", error);
        // Fallback to old endpoint (only returns accepted capes)
        try {
          const fallbackCapes = await getPlayerCapes({ player_identifier: activeAccount.id });
          setMyCapes(fallbackCapes);
          setMyPagination({
            currentPage: 0,
            pageSize: fallbackCapes.length,
            totalItems: fallbackCapes.length,
            totalPages: 1,
          });
        } catch (fallbackError) {
          console.error("Fallback also failed:", fallbackError);
        }
      } finally {
        setIsLoadingMy(false);
      }
    };

    loadMyCapes();
  }, [activeAccount]);

  // Load VANILLA capes when account becomes available and vanilla tab is active
  useEffect(() => {
    if (activeAccount && filters.showVanillaOnly && vanillaCapes.length === 0) {
      fetchOwnedCapes(activeAccount.id);
    }
  }, [activeAccount?.id, filters.showVanillaOnly, fetchOwnedCapes]);

  const hasMoreItems = useMemo(() => {
    // Search results and vanilla capes don't have pagination
    if (searchQuery && searchQuery.trim() !== "" || filters.showVanillaOnly) {
      return false;
    }
    return paginationInfo
      ? paginationInfo.currentPage < paginationInfo.totalPages - 1
      : false;
  }, [paginationInfo, searchQuery, filters.showVanillaOnly]);

  const fetchCapesData = useCallback(
    async (
      pageToFetch: number,
      currentFilters: CapeFiltersData,
      currentSearchQuery: string,
      append = false,
    ) => {
      // Prevent concurrent requests
      if (isLoadingRef.current) {
        return;
      }

      isLoadingRef.current = true;
      setLoadMoreFailed(false);

      if (append) {
        if (currentFilters.showOwnedOnly) {
          setIsFetchingMoreMy(true);
        } else {
          setIsFetchingMoreAll(true);
        }
      } else {
        if (currentFilters.showOwnedOnly) {
          setIsLoadingMy(true);
        } else {
          setIsLoadingAll(true);
        }
      }

      try {
        let response;
        const currentActiveAccount = useMinecraftAuthStore.getState().activeAccount;

        // Priority: Search > Owned Only > Browse All
        if (currentSearchQuery && currentSearchQuery.trim() !== "") {
          // Search for player capes - this should work regardless of current tab
          const playerCapesOptions: GetPlayerCapesPayloadOptions = {
            player_identifier: currentSearchQuery.trim(),
          };
          response = await getPlayerCapes(playerCapesOptions);

          // Always use the "all" setters for search results since we're searching globally
          setAllCapes(response);
          setAllPagination({
            currentPage: 0,
            pageSize: response.length,
            totalItems: response.length,
            totalPages: 1,
          });
        } else if (currentFilters.showOwnedOnly && currentActiveAccount) {
          const setCapes = getCapesSetter(currentFilters.showOwnedOnly);
          const setPagination = getPaginationSetter(currentFilters.showOwnedOnly);
          try {
            const ownedResponse = await getOwnedCapesList();
            const accepted = ownedResponse.ACCEPTED || [];
            const inReview = ownedResponse.IN_REVIEW || [];
            const denied = ownedResponse.DENIED || [];
            const allOwned = [...accepted, ...inReview, ...denied];
            setCapes(allOwned);
            setPagination({
              currentPage: 0,
              pageSize: allOwned.length,
              totalItems: allOwned.length,
              totalPages: 1,
            });
          } catch (ownedError) {
            console.warn("owned/list failed, falling back to getPlayerCapes:", ownedError);
            const fallbackCapes = await getPlayerCapes({ player_identifier: currentActiveAccount.id });
            setCapes(fallbackCapes);
            setPagination({
              currentPage: 0,
              pageSize: fallbackCapes.length,
              totalItems: fallbackCapes.length,
              totalPages: 1,
            });
          }
        } else {
          // Browse all capes
          const browseOptions: BrowseCapesOptions = {
            cursor: append ? nextCursorRef.current ?? undefined : undefined,
            limit: PAGE_SIZE,
            sort_by:
              currentFilters.sortBy === "" ? undefined : currentFilters.sortBy,
            time_frame:
              currentFilters.timeFrame === ""
                ? undefined
                : currentFilters.timeFrame,
          };
          response = await browseCapes(browseOptions);
          nextCursorRef.current = response.nextCursor;

          // Get the correct setters based on current filter
          const setCapes = getCapesSetter(currentFilters.showOwnedOnly);
          const setPagination = getPaginationSetter(currentFilters.showOwnedOnly);

          // Update data with proper state management
          setCapes((prevActualCapes) => {
            const newCapes = append ? [...prevActualCapes, ...response.capes] : response.capes;
            // Check if the data is actually different
            if (prevActualCapes.length === newCapes.length &&
                prevActualCapes.every((cape, index) => cape._id === newCapes[index]._id)) {
              return prevActualCapes; // Return same reference to prevent re-render
            }
            return newCapes;
          });
          setPagination(pageOf(pageToFetch, response));
        }
      } catch (err) {
        console.error("Error fetching capes:", err);
        toast.error(translateApiError(err, t('capes.failedToLoadCapes')));
        if (append) {
          setLoadMoreFailed(true);
        } else {
          const setCapes = getCapesSetter(currentFilters.showOwnedOnly);
          const setPagination = getPaginationSetter(currentFilters.showOwnedOnly);
          setCapes([]);
          setPagination(null);
        }
      } finally {
        isLoadingRef.current = false;
        if (append) {
          if (currentFilters.showOwnedOnly) {
            setIsFetchingMoreMy(false);
          } else {
            setIsFetchingMoreAll(false);
          }
        } else {
          if (currentFilters.showOwnedOnly) {
            setIsLoadingMy(false);
          } else {
            setIsLoadingAll(false);
          }
        }
      }
    },
    [], // Stable callback
  );

  // Handle filter/search changes that require reloading data
  useEffect(() => {
    const handleFilterChange = async () => {
      if (isLoadingRef.current) return;

      // For sort/filter changes, reload the current view
      if (currentPage === 0) {
        const currentData = filters.showOwnedOnly ? myCapes : allCapes;
        if (currentData.length > 0) {
          if (filters.showOwnedOnly) {
            setIsLoadingMy(true);
          } else {
            setIsLoadingAll(true);
          }
          try {
            await fetchCapesData(0, filters, searchQuery, false);
          } catch (error) {
            console.error("Failed to reload data:", error);
          } finally {
            if (filters.showOwnedOnly) {
              setIsLoadingMy(false);
            } else {
              setIsLoadingAll(false);
            }
          }
        }
      }
    };

    handleFilterChange();
  }, [filters.sortBy, filters.timeFrame]); // Only trigger on actual filter changes

  // Pagination useEffect
  useEffect(() => {
    const handlePagination = async () => {
      if (currentPage > 0 && !isLoadingRef.current) {
        if (filters.showOwnedOnly) {
          setIsFetchingMoreMy(true);
        } else {
          setIsFetchingMoreAll(true);
        }
        try {
          await fetchCapesData(currentPage, filters, searchQuery, true);
        } catch (error) {
          console.error("Failed to load more data:", error);
        } finally {
          if (filters.showOwnedOnly) {
            setIsFetchingMoreMy(false);
          } else {
            setIsFetchingMoreAll(false);
          }
        }
      }
    };

    handlePagination();
  }, [currentPage]);

  const loadMoreCapes = useCallback(() => {
    if (hasMoreItems && !isFetchingMore) {
      setCurrentPage((prevPage) => prevPage + 1);
    }
  }, [hasMoreItems, isFetchingMore, paginationInfo, currentPage]);

  const handleSortChange = (value: string) => {
    const newFilters = { ...filters, sortBy: value || undefined };
    const hasMajorFilterChanged = newFilters.sortBy !== filters.sortBy;

    setFilters(newFilters);
    if (hasMajorFilterChanged) {
      setSearchQuery("");
      setCurrentPage(0);
      // Trigger reload with new sort filter
      if (!isLoadingRef.current) {
        if (filters.showOwnedOnly) {
          setIsLoadingMy(true);
          fetchCapesData(0, newFilters, "", false).finally(() => {
            setIsLoadingMy(false);
          });
        } else if (!filters.showFavoritesOnly) {
          setIsLoadingAll(true);
          fetchCapesData(0, newFilters, "", false).finally(() => {
            setIsLoadingAll(false);
          });
        }
      }
    } else if (currentPage !== 0) {
      setCurrentPage(0);
    }
  };

  const handleFilterChange = (value: string) => {
    const newFilters = { ...filters, timeFrame: value || undefined };
    const hasMajorFilterChanged = newFilters.timeFrame !== filters.timeFrame;

    setFilters(newFilters);
    if (hasMajorFilterChanged) {
      setSearchQuery("");
      setCurrentPage(0);
      // Trigger reload with new time frame filter
      if (!isLoadingRef.current) {
        if (filters.showOwnedOnly) {
          setIsLoadingMy(true);
          fetchCapesData(0, newFilters, "", false).finally(() => {
            setIsLoadingMy(false);
          });
        } else if (!filters.showFavoritesOnly) {
          setIsLoadingAll(true);
          fetchCapesData(0, newFilters, "", false).finally(() => {
            setIsLoadingAll(false);
          });
        }
      }
    } else if (currentPage !== 0) {
      setCurrentPage(0);
    }
  };

  const handleSearchChange = (value: string) => {
    const previousValue = searchQuery;
    setSearchQuery(value);

    // If search is being cleared (from non-empty to empty), immediately reload default capes
    if (previousValue.trim() !== "" && value.trim() === "") {
      setCurrentPage(0);
      // Clear search results and trigger reload of default capes
      setAllCapes([]);
      setAllPagination(null);
      // Force a reload by triggering search with empty value
      if (!isLoadingRef.current) {
        setIsLoadingAll(true);
        fetchCapesData(0, filters, "", false).finally(() => {
          setIsLoadingAll(false);
        });
      }
    }
  };

  const handleSearchEnter = (value: string) => {
    // Immediately trigger search when Enter is pressed
    // This bypasses the debouncing for instant search
    if (!isLoadingRef.current) {
      fetchCapesData(0, filters, value, false);
    }
  };


  const refreshCurrentView = () => {
    console.log("[CapeBrowser] Refreshing current view...");
    // Clear current view data and reload
    setCurrentPage(0);

    if (!isLoadingRef.current) {
      if (searchQuery && searchQuery.trim() !== "") {
        // When searching, clear search results and reload
        setAllCapes([]);
        setAllPagination(null);
        setIsLoadingAll(true);
        fetchCapesData(0, filters, searchQuery, false).finally(() => {
          setIsLoadingAll(false);
        });
      } else if (filters.showOwnedOnly) {
        setMyCapes([]);
        setMyPagination(null);
        setIsLoadingMy(true);
        fetchCapesData(0, filters, "", false).finally(() => {
          setIsLoadingMy(false);
        });
      } else if (!filters.showFavoritesOnly) {
        setAllCapes([]);
        setAllPagination(null);
        setIsLoadingAll(true);
        fetchCapesData(0, filters, "", false).finally(() => {
          setIsLoadingAll(false);
        });
      }
      // Favorites don't need clearing as they're computed from existing data
    }
  };

  const unequipNoriskCape = async () => {
    if (!activeAccount) return;
    const { customCapeHash: wornCapeHash } = await getEquippedCosmetics(activeAccount.id);
    if (wornCapeHash) await unequipCape();
    setEquippedNoriskOverride(null);
  };

  const equipVanillaCape = async (capeId: string) => {
    await useVanillaCapeStore.getState().equipCape(capeId);
    await unequipNoriskCape();
  };

  const handleEquipCape = async (capeHash: string) => {
    if (capeHash === NO_CAPE_ID) {
      await handleUnequipCape(filters.showVanillaOnly);
      return;
    }

    setIsEquippingCapeId(capeHash);

    const promise = filters.showVanillaOnly
      ? equipVanillaCape(capeHash)
      : equipCape(capeHash);

    toast.promise(promise, {
      loading: t('capes.equippingCape'),
      success: () => {
        setIsEquippingCapeId(null);
        if (!filters.showVanillaOnly) setEquippedNoriskOverride(capeHash);
        return t('capes.capeEquippedSuccess');
      },
      error: (err: any) => {
        setIsEquippingCapeId(null);
        console.error("Error equipping cape:", err);
        return t('capes.failedToEquipCape', { error: translateApiError(err, t('common.unknownError')) });
      },
    });
  };

  const handleUnequipCape = async (alsoUnequipVanillaCape = false) => {
    setIsEquippingCapeId(NO_CAPE_ID);
    try {
      await Promise.all([
        unequipNoriskCape(),
        ...(alsoUnequipVanillaCape
          ? [useVanillaCapeStore.getState().equipCape(null)]
          : []),
      ]);
      setSelectedCape(NO_CAPE_SELECTION);
      toast.success(t('capes.capeUnequippedSuccess'));
    } catch (err: any) {
      console.error("Error unequipping cape:", err);
      toast.error(t('capes.failedToUnequipCape', { error: translateApiError(err, t('common.unknownError')) }));
    } finally {
      setIsEquippingCapeId(null);
    }
  };

  const handleDeleteCapeClick = (cape: CosmeticCape) => {
    showModal('delete-cape-modal', (
      <ConfirmDeletionModal
        capeToDelete={cape}
        onConfirmDelete={async () => {
          try {
            await deleteCape(cape._id);
            toast.success(t('capes.capeDeletedSuccess'));
            refreshCurrentView();
            hideModal('delete-cape-modal');
          } catch (err: any) {
            console.error("Error deleting cape:", err);
            toast.error(t('capes.failedToDeleteCape', { error: translateApiError(err, t('common.unknownError')) }));
          }
        }}
        onCancelDelete={() => hideModal('delete-cape-modal')}
      />
    ));
  };

  const handleModeratorDeleteCapeClick = (cape: CosmeticCape) => {
    showModal('mod-delete-cape-modal', (
      <ConfirmDeletionModal
        capeToDelete={cape}
        showReasonInput
        onConfirmDelete={async (reason?: string) => {
          try {
            await deleteCape(cape._id, undefined, undefined, reason);
            toast.success(t('capes.capeDeletedSuccess'));
            refreshCurrentView();
            hideModal('mod-delete-cape-modal');
          } catch (err: any) {
            console.error("Error deleting cape (moderator):", err);
            toast.error(t('capes.failedToDeleteCape', { error: translateApiError(err, t('common.unknownError')) }));
          }
        }}
        onCancelDelete={() => hideModal('mod-delete-cape-modal')}
      />
    ));
  };

  const openFilePickerAndUpload = async () => {
    try {
      const selectedFile = await open({
        multiple: false,
        directory: false,
        filters: [{ name: t('capes.pngImages'), extensions: ["png"] }],
      });
      if (!selectedFile) return;
      const filePath = selectedFile as string;
      try {
        const imageUrl = convertFileSrc(filePath);

        showModal('upload-cape-modal', (
          <UploadCapeModal
            previewImageUrl={imageUrl}
            previewImagePath={filePath}
            formatErrorMessage={formatErrorMessage}
            isWarningMessage={isWarningMessage}
            onCancelUpload={handleCancelUpload}
          />
        ));
      } catch (err: any) {
        console.error("Error creating preview URL:", err);
        toast.error(t('capes.couldntPreviewFile', { error: translateApiError(err, t('common.unknownError')) }));
      }
    } catch (err: any) {
      console.error("Error selecting cape file:", err);
      toast.error(
        t('capes.failedToSelectCapeFile', { error: translateApiError(err, t('common.unknownError')) }),
      );
    }
  };

  const handleUploadClick = () => {
    if (useThemeStore.getState().hasAcceptedCapeGuidelines) {
      openFilePickerAndUpload();
      return;
    }

    showModal('cape-guidelines-modal', (
      <CapeGuidelinesModal
        onAccept={() => {
          hideModal('cape-guidelines-modal');
          openFilePickerAndUpload();
        }}
        onClose={() => hideModal('cape-guidelines-modal')}
      />
    ));
  };

  const handleCancelUpload = () => {
    hideModal('upload-cape-modal');
  };


  const [showTemplateMenu, setShowTemplateMenu] = useState(false);
  const templateMenuRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!showTemplateMenu) return;
    const handleClick = (e: MouseEvent) => {
      if (templateMenuRef.current && !templateMenuRef.current.contains(e.target as Node)) {
        setShowTemplateMenu(false);
      }
    };
    document.addEventListener('mousedown', handleClick);
    return () => document.removeEventListener('mousedown', handleClick);
  }, [showTemplateMenu]);

  const handleDownloadTemplate = async (withElytra: boolean) => {
    setShowTemplateMenu(false);
    const promise = downloadTemplateAndOpenExplorer(withElytra);
    toast.promise(promise, {
      loading: t('capes.downloadingTemplate'),
      success: t('capes.templateDownloadedSuccess'),
      error: (err: any) =>
        t('capes.failedToDownloadTemplate', { error: translateApiError(err, t('common.unknownError')) }),
    });
  };

  const capesForList = useMemo(() => {
    return capesData; // Return the same reference if data hasn't changed
  }, [capesData]);

  return (
    <div className="h-full flex flex-col overflow-hidden p-4 relative">
      {activeAccount && (
        <RailPanel>
          <CapePanel
            selection={panelSelection}
            equippedCapeId={equippedCapeId}
            busy={isEquippingCapeId !== null}
            canFavorite={!filters.showVanillaOnly}
            onEquip={handleEquipCape}
          />
        </RailPanel>
      )}
      <div className={`flex-1 hover-scrollbar${activeAccount ? "" : " flex flex-col"}`}>
        {/* Group tabs and search. Hidden while signed out: every filter here
            needs an account, so the bar would only offer dead controls above an
            empty list. */}
        {activeAccount && (<>
        <div className="mb-4">
              <div className="flex items-center gap-2 flex-wrap">
                <button
                  onClick={() => {
                    const newFilters = { ...filters, showOwnedOnly: false, showFavoritesOnly: false, showVanillaOnly: false };
                    setFilters(newFilters);
                    setSearchQuery("");
                    setCurrentPage(0);
                    if (!isLoadingRef.current) {
                      setIsLoadingAll(true);
                      fetchCapesData(0, newFilters, "", false).finally(() => {
                        setIsLoadingAll(false);
                      });
                    }
                  }}
                  className={`h-[42px] px-3 rounded-lg font-smallcaps text-base transition-all duration-200 flex items-center gap-2 border-2 ${
                    !filters.showOwnedOnly && !filters.showFavoritesOnly && !filters.showVanillaOnly
                      ? 'text-white'
                      : 'text-white/70 bg-black/30 hover:bg-black/40 border-white/10 hover:border-white/20'
                  }`}
                  style={{
                    backgroundColor: (!filters.showOwnedOnly && !filters.showFavoritesOnly && !filters.showVanillaOnly) ? `${accentColor.value}20` : undefined,
                    borderColor: (!filters.showOwnedOnly && !filters.showFavoritesOnly && !filters.showVanillaOnly) ? accentColor.value : undefined,
                  }}
                >
                  <span className="lowercase">{t('capes.all')}</span>
                </button>

                <button
                  onClick={() => {
                    if (!activeAccount) return;
                    const newFilters = { ...filters, showOwnedOnly: true, showFavoritesOnly: false, showVanillaOnly: false };
                    setFilters(newFilters);
                    setSearchQuery("");
                    setCurrentPage(0);
                    if (!isLoadingRef.current && activeAccount) {
                      setIsLoadingMy(true);
                      fetchCapesData(0, newFilters, "", false).finally(() => {
                        setIsLoadingMy(false);
                      });
                    }
                  }}
                  disabled={!activeAccount}
                  className={`h-[42px] px-3 rounded-lg font-smallcaps text-base transition-all duration-200 flex items-center gap-2 border-2 ${
                    filters.showOwnedOnly && !filters.showFavoritesOnly && !filters.showVanillaOnly
                      ? 'text-white'
                      : 'text-white/70 bg-black/30 hover:bg-black/40 border-white/10 hover:border-white/20'
                  } ${!activeAccount ? 'opacity-50 cursor-not-allowed' : ''}`}
                  style={{
                    backgroundColor: (filters.showOwnedOnly && !filters.showFavoritesOnly && !filters.showVanillaOnly) ? `${accentColor.value}20` : undefined,
                    borderColor: (filters.showOwnedOnly && !filters.showFavoritesOnly && !filters.showVanillaOnly) ? accentColor.value : undefined,
                  }}
                  title={!activeAccount ? t('capes.noActiveAccount') : undefined}
                >
                  <span className="lowercase">{t('capes.myCapes')}</span>
                </button>

                <button
                  onClick={() => {
                    const newFilters = { ...filters, showOwnedOnly: false, showFavoritesOnly: true, showVanillaOnly: false };
                    setFilters(newFilters);
                    setSearchQuery("");
                    setCurrentPage(0);
                  }}
                  className={`h-[42px] px-3 rounded-lg font-smallcaps text-base transition-all duration-200 flex items-center gap-2 border-2 ${
                    filters.showFavoritesOnly && !filters.showVanillaOnly
                      ? 'text-white'
                      : 'text-white/70 bg-black/30 hover:bg-black/40 border-white/10 hover:border-white/20'
                  }`}
                  style={{
                    backgroundColor: (filters.showFavoritesOnly && !filters.showVanillaOnly) ? `${accentColor.value}20` : undefined,
                    borderColor: (filters.showFavoritesOnly && !filters.showVanillaOnly) ? accentColor.value : undefined,
                  }}
                >
                  <span className="lowercase">{t('capes.favorites')}</span>
                </button>

                <button
                  onClick={() => {
                    if (!activeAccount) return;
                    const newFilters = { ...filters, showOwnedOnly: false, showFavoritesOnly: false, showVanillaOnly: true };
                    setFilters(newFilters);
                    setSearchQuery("");
                    setCurrentPage(0);
                  }}
                  disabled={!activeAccount}
                  className={`h-[42px] px-3 rounded-lg font-smallcaps text-base transition-all duration-200 flex items-center gap-2 border-2 ${
                    filters.showVanillaOnly
                      ? 'text-white'
                      : 'text-white/70 bg-black/30 hover:bg-black/40 border-white/10 hover:border-white/20'
                  } ${!activeAccount ? 'opacity-50 cursor-not-allowed' : ''}`}
                  style={{
                    backgroundColor: filters.showVanillaOnly ? `${accentColor.value}20` : undefined,
                    borderColor: filters.showVanillaOnly ? accentColor.value : undefined,
                  }}
                  title={!activeAccount ? t('capes.noActiveAccount') : undefined}
                >
                  <span className="lowercase">{t('capes.vanilla')}</span>
                </button>
              </div>
            </div>
            {/* Search & Filters */}
            <div className="mb-6 pb-4 border-b border-white/10">
              <div className="flex items-center gap-4">
                <div className="flex-1 min-w-0">
                  {!filters.showVanillaOnly ? (
                    <SearchWithFilters
                      compact
                      placeholder={t('capes.searchPlayerPlaceholder')}
                      searchValue={searchQuery}
                      onSearchChange={handleSearchChange}
                      onSearchEnter={handleSearchEnter}
                      sortOptions={sortOptions}
                      sortValue={filters.sortBy || ""}
                      onSortChange={handleSortChange}
                      filterOptions={filterOptions}
                      filterValue={filters.timeFrame || ""}
                      onFilterChange={handleFilterChange}
                    />
                  ) : (
                    <SearchWithFilters
                      compact
                      placeholder={t('capes.searchVanillaCapePlaceholder')}
                      searchValue={searchQuery}
                      onSearchChange={handleSearchChange}
                      onSearchEnter={handleSearchEnter}
                      sortOptions={[]} // No sorting options for vanilla capes
                      sortValue=""
                      onSortChange={() => {}} // No-op
                      filterOptions={[]} // No time frame filters for vanilla capes
                      filterValue=""
                      onFilterChange={() => {}} // No-op
                    />
                  )}
                </div>

                {/* Action Buttons */}
                <div className="flex items-center gap-3">
                  {activeAccount && (
                    <>
                      <div className="relative" ref={templateMenuRef}>
                        <button
                          onClick={() => setShowTemplateMenu(!showTemplateMenu)}
                          className="flex items-center gap-2 px-4 py-2 bg-black/30 hover:bg-black/40 text-white/70 hover:text-white border border-white/10 hover:border-white/20 rounded-lg font-smallcaps text-base transition-all duration-200"
                          title={t('capes.downloadTemplate')}
                        >
                          <div className="w-4 h-4 flex items-center justify-center">
                            <Icon icon="solar:download-bold" className="w-4 h-4" />
                          </div>
                          <span>{t('capes.template')}</span>
                          <Icon icon="solar:alt-arrow-down-bold" className="w-3 h-3" />
                        </button>
                        {showTemplateMenu && (
                          <div className="absolute top-full left-0 mt-1 z-50 bg-black/80 backdrop-blur-md border border-white/20 rounded-lg overflow-hidden min-w-[180px]">
                            <button
                              onClick={() => handleDownloadTemplate(false)}
                              className="w-full flex items-center gap-2 px-4 py-2.5 text-white/70 hover:text-white hover:bg-white/10 font-smallcaps text-sm transition-all duration-200"
                            >
                              <Icon icon="solar:download-bold" className="w-4 h-4" />
                              <span>{t('capes.templateWithoutElytra')}</span>
                            </button>
                            <button
                              onClick={() => handleDownloadTemplate(true)}
                              className="w-full flex items-center gap-2 px-4 py-2.5 text-white/70 hover:text-white hover:bg-white/10 font-smallcaps text-sm transition-all duration-200"
                            >
                              <Icon icon="solar:download-bold" className="w-4 h-4" />
                              <span>{t('capes.templateWithElytra')}</span>
                            </button>
                          </div>
                        )}
                      </div>

                      <button
                        onClick={handleUploadClick}
                        className="flex items-center gap-2 px-4 py-2 bg-black/30 hover:bg-black/40 text-white/70 hover:text-white border border-white/10 hover:border-white/20 rounded-lg font-smallcaps text-base transition-all duration-200"
                        title={t('capes.uploadCape')}
                      >
                        <div className="w-4 h-4 flex items-center justify-center">
                          <Icon icon="solar:upload-bold" className="w-4 h-4" />
                        </div>
                        <span>{t('capes.upload')}</span>
                      </button>
                    </>
                  )}
                </div>
              </div>
            </div>
            </>)}

            {/* Cape List */}
            {activeAccount && filters.showVanillaOnly && vanillaLoadFailed ? (
              <EmptyState
                icon="solar:danger-triangle-bold"
                message={t('capes.failedToLoadCapes')}
                description={t('mcreal.error.body')}
                smallDescription
                compact
                fullHeight={false}
                action={
                  <Button size="sm" disabled={isLoadingVanilla} onClick={() => fetchOwnedCapes(activeAccount.id, true)}>
                    {t('common.try_again')}
                  </Button>
                }
              />
            ) : (
              <CapeList
                capes={capesForList}
                onSelectCape={setSelectedCape}
                onEquipCape={handleEquipCape}
                selectedCapeId={panelSelection?.capeId ?? null}
                isLoading={isLoading}
                isEquippingCapeId={isEquippingCapeId}
                equippedCapeId={equippedCapeId}
                searchQuery={searchQuery}
                canDelete={(filters.showOwnedOnly && !!activeAccount) && !(searchQuery && searchQuery.trim() !== "") && !filters.showVanillaOnly}
                onDeleteCape={handleDeleteCapeClick}
                loadMoreItems={loadMoreCapes}
                hasMoreItems={hasMoreItems}
                isFetchingMore={isFetchingMore}
                loadMoreFailed={loadMoreFailed}
                onTriggerUpload={activeAccount ? handleUploadClick : undefined}
                onDownloadTemplate={activeAccount ? () => setShowTemplateMenu(true) : undefined}
                groupFavoritesInHeader={filters.showFavoritesOnly}
                showFavoritesOnly={filters.showFavoritesOnly}
                isVanilla={filters.showVanillaOnly}
                showReviewState={filters.showOwnedOnly}
                isExperimental={isExperimental}
                isModerator={isModerator && !filters.showOwnedOnly && !filters.showVanillaOnly}
                onModeratorDeleteCape={isModerator && !filters.showVanillaOnly && !filters.showOwnedOnly ? handleModeratorDeleteCapeClick : undefined}
              />
            )}
      </div>
    </div>
  );
}
