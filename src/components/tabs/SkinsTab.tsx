import type React from "react";
import { memo, useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { setDiscordState } from "../../utils/discordRpc";
import type { TexturesData } from "../../types/minecraft";
import type { MinecraftSkin, SkinVariant } from "../../types/localSkin";
import { useMinecraftAuthStore } from "../../store/minecraft-auth-store";
import { MinecraftSkinService } from "../../services/minecraft-skin-service";
import { Icon } from "@iconify/react";
import { StatusMessage } from "../ui/StatusMessage";
import { SignedOutState } from "../account/SignedOutState";
import { SkinViewer } from "../launcher/SkinViewer";
import { useDebounce } from "../../hooks/useDebounce";
import { useThemeStore } from "../../store/useThemeStore";
import { useSkinStore } from "../../store/useSkinStore";
import { toast } from "react-hot-toast";
import { SearchWithFilters } from "../ui/SearchWithFilters";
import { useGlobalModal } from "../../hooks/useGlobalModal";
import { AddSkinModal } from "../modals/AddSkinModal";
import { cn } from "../../lib/utils";
import { useSkinPreview } from "../../hooks/useSkinPreview";
import { parseErrorMessage } from "../../utils/error-utils";
import { translateApiError } from "../../utils/nrc-error-translations";
import { RailPanel } from "../ads/AdRail";
import { PlayerPreview3D } from "../launcher/PlayerPreview3D";
import { AccentButton } from "../ui/AccentButton";
import { CardContextMenu, useCardContextMenu } from "../ui/CardContextMenu";
import type { ContextMenuItem } from "../ui/SettingsContextMenu";
import { skinsMissingFrom } from "../../utils/skin-list";

function useDelayedFlag(active: boolean, delayMs: number): boolean {
  const [shown, setShown] = useState(false);

  useEffect(() => {
    if (!active) {
      setShown(false);
      return;
    }
    const id = setTimeout(() => setShown(true), delayMs);
    return () => clearTimeout(id);
  }, [active, delayMs]);

  return shown;
}

const PREVIEW_WIDTH = 120;
const PREVIEW_HEIGHT = 190;

interface PanelSkin {
  textureUrl: string;
  variant: SkinVariant;
}

interface SkinPanelProps {
  skin: PanelSkin | null;
  applied: boolean;
  busy: boolean;
  onApply?: () => void;
}

function SkinPanel({ skin, applied, busy, onApply }: SkinPanelProps) {
  const { t } = useTranslation();

  return (
    <>
      <PlayerPreview3D skinUrl={skin?.textureUrl ?? null} variant={skin?.variant} />
      <AccentButton disabled={!onApply || busy || applied} onClick={() => onApply?.()}>
        {busy ? t("skins.applying") : applied ? t("skins.applied") : t("skins.applySkin")}
      </AccentButton>
    </>
  );
}

const SkinPreview = memo(
  ({
    skin,
    index,
    loading,
    localSkinsLoading,
    selectedLocalSkin,
    isApplied,
    savedInGame,
    onClick,
    onEditSkin,
    onDeleteSkin,
    onContextMenu,
  }: {
    skin: MinecraftSkin;
    index: number;
    loading: boolean;
    localSkinsLoading: boolean;
    selectedLocalSkin: MinecraftSkin | null;
    isApplied?: boolean;
    savedInGame?: boolean;
    onClick: (skin: MinecraftSkin) => void;
    onEditSkin?: (
      skin: MinecraftSkin,
      event: React.MouseEvent<HTMLButtonElement>,
    ) => void;
    onDeleteSkin?: (
      skinId: string,
      skinName: string,
      event: React.MouseEvent<HTMLButtonElement>,
    ) => void;
    onContextMenu?: (skin: MinecraftSkin, event: React.MouseEvent) => void;
  }) => {
    const [isHovered, setIsHovered] = useState(false);
    const accentColor = useThemeStore((state) => state.accentColor);
    const isBackgroundAnimationEnabled = useThemeStore(
      (state) => state.isBackgroundAnimationEnabled,
    );
    const { t } = useTranslation();
    const isSelected = selectedLocalSkin?.id === skin.id;
    const highlighted = isHovered || isSelected;
    const isDisabled = loading && isSelected;

    const { url: previewUrl, loading: isRenderLoading } = useSkinPreview(true, {
      textureUrl: skin.base64_data
        ? `data:image/png;base64,${skin.base64_data}`
        : null,
      variant: skin.variant,
      width: PREVIEW_WIDTH,
      height: PREVIEW_HEIGHT,
    });
    const canShowSpinner = useDelayedFlag(isRenderLoading, 500);

    const animationStyle = isBackgroundAnimationEnabled
      ? { animationDelay: `${index * 0.075}s` }
      : {};
    const animationClasses = isBackgroundAnimationEnabled
      ? "animate-in fade-in duration-500 fill-mode-both"
      : "";

    return (
      <div
        key={skin.id}
        style={{
          ...animationStyle,
          backgroundColor: highlighted ? `${accentColor.value}20` : undefined,
          borderColor: isSelected ? accentColor.value : isHovered ? `${accentColor.value}60` : undefined,
        }}
        className={cn(
          "group relative flex flex-col gap-3 p-3 rounded-lg bg-black/20 border border-white/10 hover:border-white/20 transition-all duration-200 cursor-pointer",
          animationClasses,
          isDisabled ? "opacity-60 pointer-events-none" : ""
        )}
        onClick={() => !isDisabled && onClick(skin)}
        onContextMenu={(event) => {
          if (isDisabled) return;
          onContextMenu?.(skin, event);
        }}
        onMouseEnter={() => setIsHovered(true)}
        onMouseLeave={() => setIsHovered(false)}
      >
        {savedInGame && (
          <div
            className="absolute top-2 left-2 z-20 flex items-center gap-1 px-1.5 py-0.5 rounded bg-black/50 border border-white/10 text-white/70 text-xs font-minecraft"
            title={t('skins.savedInGameHint')}
          >
            <Icon icon="solar:gamepad-bold" className="w-3 h-3" />
            <span>{t('skins.savedInGame')}</span>
          </div>
        )}

        {/* Action buttons - top right */}
        <div className="absolute top-2 right-2 z-20 flex flex-col gap-1 opacity-0 group-hover:opacity-100 transition-opacity">
          {onEditSkin && (
            <button
              onClick={(event) => {
                event.preventDefault();
                event.stopPropagation();
                onEditSkin(skin, event);
              }}
              className="w-7 h-7 flex items-center justify-center bg-black/30 hover:bg-black/50 text-white/70 hover:text-white border border-white/10 hover:border-white/20 rounded transition-all duration-200"
              title={t('skins.editProperties')}
              disabled={isDisabled}
            >
              <Icon icon="solar:pen-bold" className="w-4 h-4" />
            </button>
          )}

          {onDeleteSkin && (
            <button
              onClick={(event) => {
                event.preventDefault();
                event.stopPropagation();
                onDeleteSkin(skin.id, skin.name, event);
              }}
              className="w-7 h-7 flex items-center justify-center bg-black/30 hover:bg-red-700/80 text-white/70 hover:text-white border border-white/10 hover:border-white/20 rounded transition-all duration-200"
              title={t('skins.deleteSkin')}
              disabled={isDisabled}
            >
              <Icon
                icon="solar:trash-bin-trash-bold"
                className="w-4 h-4"
              />
            </button>
          )}
        </div>

        {/* Skin content */}
        <div className="flex flex-col items-center gap-3 relative z-10 w-full">
          {/* Skin Image */}
          <div
            className="relative flex-shrink-0 rounded-lg flex items-center justify-center overflow-hidden border border-transparent transition-all duration-300 ease-out"
            style={{
              width: `${PREVIEW_WIDTH}px`,
              height: `${PREVIEW_HEIGHT}px`,
            }}
          >
            {isRenderLoading && canShowSpinner ? (
              <div className="flex flex-col items-center justify-center space-y-2">
                <div className="w-8 h-8 border-4 border-t-transparent border-[var(--accent)] rounded-full animate-spin"></div>
                <p className="font-smallcaps text-xs text-white/70">{t('skins.loading')}</p>
              </div>
            ) : !isRenderLoading ? (
              <SkinViewer
                skinUrl={previewUrl}
                width={PREVIEW_WIDTH}
                height={PREVIEW_HEIGHT}
                fill
                className="rounded-sm block"
              />
            ) : null}

            {/* Applying overlay */}
            {isDisabled && (
              <div className="absolute inset-0 bg-black/80 backdrop-blur-sm flex flex-col items-center justify-center rounded-lg">
                <Icon
                  icon="svg-spinners:ring-resize"
                  className="w-8 h-8 mb-1"
                  style={{ color: accentColor.value }}
                />
                <span className="font-smallcaps text-xs text-white">
                  {t('skins.applying')}
                </span>
              </div>
            )}
          </div>

          <div className="flex-grow min-w-0 w-full text-center">
            <h3
              className="font-minecraft text-white text-base whitespace-nowrap overflow-hidden text-ellipsis max-w-full normal-case mb-1"
              title={skin.name}
            >
              {skin.name}
            </h3>

            {/* Skin Variant & Applied Status */}
            <div className="flex items-center justify-center gap-2 text-xs font-minecraft">
              <div className="text-white/60 flex items-center gap-1">
                <Icon
                  icon="solar:palette-bold"
                  className="w-3 h-3 text-white/50"
                />
                <span>{skin.variant === "slim" ? t('skins.slim') : t('skins.classic')}</span>
              </div>

              {isApplied && (
                <>
                  <div className="w-px h-3 bg-white/30"></div>
                  <div className="text-green-400 flex items-center gap-1">
                    <Icon
                      icon="solar:check-circle-bold"
                      className="w-3 h-3"
                    />
                    <span>{t('skins.applied')}</span>
                  </div>
                </>
              )}
            </div>
          </div>
        </div>
      </div>
    );
  },
);

const AddSkinCard = memo(
  ({ index, onClick }: { index: number; onClick: () => void }) => {
    const [isHovered, setIsHovered] = useState(false);
    const { t } = useTranslation();
    const isBackgroundAnimationEnabled = useThemeStore(
      (state) => state.isBackgroundAnimationEnabled,
    );
    const accentColor = useThemeStore((state) => state.accentColor);

    const animationStyle = isBackgroundAnimationEnabled
      ? { animationDelay: `${index * 0.075}s` }
      : {};
    const animationClasses = isBackgroundAnimationEnabled
      ? "animate-in fade-in duration-500 fill-mode-both"
      : "";

    return (
      <div
        key={`add-skin-${index}`}
        style={animationStyle}
        className={cn(
          "relative flex flex-col gap-3 p-3 rounded-lg bg-black/20 border border-dashed border-white/10 hover:border-white/30 transition-all duration-200 cursor-pointer",
          animationClasses
        )}
        onClick={onClick}
        onMouseEnter={() => setIsHovered(true)}
        onMouseLeave={() => setIsHovered(false)}
      >
        {/* Skin content */}
        <div className="flex flex-col items-center gap-3 relative z-10 w-full">
          {/* Skin Image */}
          <div
            className="relative flex-shrink-0 rounded-lg flex items-center justify-center overflow-hidden border border-transparent transition-all duration-300 ease-out"
            style={{
              width: `${PREVIEW_WIDTH}px`,
              height: `${PREVIEW_HEIGHT}px`,
            }}
          >
            <SkinViewer
              skinUrl="/skins/default_skin_full.png"
              width={PREVIEW_WIDTH}
              height={PREVIEW_HEIGHT}
              fill
              className="rounded-sm block opacity-70 hover:opacity-100 transition-opacity"
            />

            <div className="absolute inset-0 flex items-center justify-center">
              <Icon
                icon="solar:add-circle-bold"
                className="w-12 h-12 text-white/70 hover:text-white transition-colors"
                style={{ color: isHovered ? accentColor.value : undefined }}
              />
            </div>
          </div>

          <div className="flex-grow min-w-0 w-full text-center">
            <h3
              className="font-minecraft text-white text-base whitespace-nowrap overflow-hidden text-ellipsis max-w-full normal-case mb-1"
              title={t('skins.addNewSkin')}
            >
              {t('skins.addNewSkin')}
            </h3>

            <p className="truncate text-xs font-minecraft text-white/60" title={t('skins.uploadOrImport')}>
              {t('skins.uploadOrImport')}
            </p>
          </div>
        </div>
      </div>
    );
  },
);


export function SkinsTab() {
  const {
    activeAccount,
    isLoading: accountLoading,
    error: accountError,
  } = useMinecraftAuthStore();
  const { showModal, hideModal } = useGlobalModal();
  const { t } = useTranslation();
  const { selectedSkinId, setSelectedSkinId } = useSkinStore();

  useEffect(() => { setDiscordState("Browsing Skins"); }, []);
  const [loading, setLoading] = useState<boolean>(false);
  const [localSkins, setLocalSkins] = useState<MinecraftSkin[]>([]);
  const [accountSkins, setAccountSkins] = useState<MinecraftSkin[]>([]);
  const [localSkinsLoading, setLocalSkinsLoading] = useState<boolean>(false);
  const [localSkinsError, setLocalSkinsError] = useState<string | null>(null);
  const [selectedLocalSkin, setSelectedLocalSkin] =
    useState<MinecraftSkin | null>(null);
  const [search, setSearch] = useState<string>("");
  const [currentSkinId, setCurrentSkinId] = useState<string | null>(null);
  const [currentTexture, setCurrentTexture] = useState<{ url: string; variant: SkinVariant } | null>(null);

  const debouncedSearch = useDebounce(search, 250);

  const inGameSkins = useMemo(
    () => skinsMissingFrom(localSkins, accountSkins),
    [localSkins, accountSkins],
  );
  const allSkins = useMemo(() => [...localSkins, ...inGameSkins], [localSkins, inGameSkins]);

  const filteredSkins = useMemo(() => {
    if (!debouncedSearch.trim()) return allSkins;
    return allSkins.filter((skin) =>
      skin.name.toLowerCase().includes(debouncedSearch.toLowerCase()),
    );
  }, [allSkins, debouncedSearch]);

  const loadSkinData = useCallback(async () => {
    if (!activeAccount) return;

    setLoading(true);

    try {
      const data = await MinecraftSkinService.getUserSkinData();

      if (data?.properties) {
        const texturesProp = data.properties.find(
          (prop: { name: string; value: string }) => prop.name === "textures",
        );

        if (texturesProp) {
          try {
            const decodedValue = atob(texturesProp.value);
            const texturesJson = JSON.parse(decodedValue) as TexturesData;
            const skinInfo = texturesJson.textures?.SKIN;

            if (skinInfo?.url) {
              const urlParts = skinInfo.url.split("/");
              const skinIdFromUrl = urlParts[urlParts.length - 1].split(".")[0];
              setCurrentSkinId(skinIdFromUrl);
              setCurrentTexture({
                url: skinInfo.url,
                variant: skinInfo.metadata?.model === "slim" ? "slim" : "classic",
              });
            }
          } catch (e) {
            console.error("Error parsing skin textures:", e);
            toast.error(t('skins.failedToParseSkinDetails'));
          }
        }
      }
    } catch (err) {
      console.error("Error loading skin data:", err);
      toast.error(parseErrorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [activeAccount]);

  const loadLocalSkins = useCallback(async () => {
    setLocalSkinsLoading(true);
    setLocalSkinsError(null);

    try {
      const skins = await MinecraftSkinService.getAllSkins();

      setLocalSkins(skins);
      console.log(`Loaded ${skins.length} local skins`);

      if (selectedSkinId) {
        const selectedSkin = skins.find((skin) => skin.id === selectedSkinId);
        if (selectedSkin) {
          setSelectedLocalSkin(selectedSkin);
        }
      }
      setLocalSkinsLoading(false);
    } catch (err) {
      console.error("Error loading local skins:", err);
      setLocalSkinsError(parseErrorMessage(err));
      setLocalSkinsLoading(false);
    }
  }, [selectedSkinId]);

  const activeAccountId = activeAccount?.id;
  useEffect(() => {
    setAccountSkins([]);
    if (!activeAccountId) return;

    let cancelled = false;
    MinecraftSkinService.getAccountSkins()
      .then((skins) => {
        if (!cancelled) setAccountSkins(skins);
      })
      .catch((err) => console.warn("Could not load the skins saved in the game:", err));
    return () => {
      cancelled = true;
    };
  }, [activeAccountId]);

  // No account bootstrap here on purpose. This used to call initializeAccounts()
  // whenever there was no active account, with accountLoading in the dependency
  // list — so with nobody signed in it looped forever: fetch, flip loading,
  // re-run, fetch again. The tab sat on "Loading account..." and hammered the
  // backend. The account list is loaded once at startup (App and the header
  // bar), which is all this tab needs.
  useEffect(() => {
    if (activeAccount) {
      loadSkinData();
    }

    loadLocalSkins();
  }, [activeAccount, loadSkinData, loadLocalSkins]);

  const startEditSkin = (
    skin: MinecraftSkin | null,
    event?: React.MouseEvent<HTMLButtonElement>,
  ) => {
    event?.stopPropagation();
    showModal('add-skin-modal', (
      <AddSkinModal
        skin={skin}
        onSave={saveSkin}
        onSaveAndApply={saveAndApplySkin}
        onAdd={addSkin}
        isLoading={localSkinsLoading}
      />
    ));
  };

  const saveSkin = async (skin: MinecraftSkin) => {
    if (!skin) return;

    try {
      const updatedSkin = await MinecraftSkinService.updateSkinProperties(
        skin.id,
        skin.name,
        skin.variant,
      );

      if (updatedSkin) {
        setLocalSkins((prevSkins) =>
          prevSkins.map((s) => (s.id === updatedSkin.id ? updatedSkin : s)),
        );
        if (selectedLocalSkin?.id === updatedSkin.id) {
          setSelectedLocalSkin(updatedSkin);
        }
        hideModal('add-skin-modal');
      } else {
        toast.error(t('skins.skinNotFound'));
      }
    } catch (err) {
      console.error("Error updating skin properties:", err);
      toast.error(parseErrorMessage(err));
    }
  };

  const addSkin = async (
    skinInput: string,
    targetName: string,
    targetVariant: SkinVariant,
    description?: string | null,
  ) => {
    try {
      const newSkin = await MinecraftSkinService.addSkinLocally(
        skinInput,
        targetName,
        targetVariant,
        description,
      );
      setLocalSkins((prevSkins) =>
        [...prevSkins, newSkin].sort((a, b) => a.name.localeCompare(b.name)),
      );
      hideModal('add-skin-modal');
    } catch (err) {
      console.error("Error adding new skin:", err);
      const errorMessage =
        parseErrorMessage(err);
      toast.error(t('skins.failedToAddSkin', { error: errorMessage }));
    }
  };

  const handleDeleteSkin = async (skinId: string, skinName: string) => {
    const deletePromise = async () => {
      const removed = await MinecraftSkinService.removeSkin(skinId);
      if (!removed) {
        throw new Error(
          t("skins.not_found_or_deleted", { name: skinName }),
        );
      }
      return removed;
    };

    toast.promise(
      deletePromise(),
      {
        loading: t('skins.deletingSkin', { name: skinName }),
        success: () => {
          setLocalSkins((prevSkins) =>
            prevSkins.filter((s) => s.id !== skinId),
          );
          if (selectedLocalSkin?.id === skinId) {
            setSelectedLocalSkin(null);
            setSelectedSkinId(null);
          }
          return t('skins.deletedSkinSuccess', { name: skinName });
        },
        error: (err) => {
          console.error("Error deleting skin:", err);
          return parseErrorMessage(err);
        },
      },
      {
        success: { duration: 4000 },
        error: { duration: 5000 },
      },
    );
  };

  const saveAndApplySkin = async (skin: MinecraftSkin) => {
    try {
      await saveSkin(skin);
      await applyLocalSkin(skin);
    } catch (err) {
      console.error("Save and apply failed:", err);
      toast.error(parseErrorMessage(err));
    }
  };

  const applyLocalSkin = async (skin: MinecraftSkin) => {
    if (!activeAccount) {
      toast.error(t('skins.mustBeLoggedIn'));
      return;
    }

    if (isSkinApplied(skin)) {
      toast.error(t('skins.skinAlreadyApplied', { name: skin.name }));
      return;
    }

    setLoading(true);
    setSelectedLocalSkin(skin);

    try {
      await MinecraftSkinService.applySkinFromBase64(
        skin.base64_data,
        skin.variant,
        skin.name,
      );

      toast.success(
        t('skins.appliedSkinSuccess', { name: skin.name, variant: skin.variant }),
      );
      await loadSkinData();
    } catch (err) {
      console.error("Error applying local skin:", err);
      toast.error(translateApiError(err));
    } finally {
      setLoading(false);
    }
  };

  const isSkinApplied = (skin: MinecraftSkin): boolean => {
    if (!currentSkinId) return false;
    return skin.id === currentSkinId;
  };

  const skinMenuItems: ContextMenuItem<MinecraftSkin>[] = [
    {
      id: "apply",
      label: t("skins.applySkin"),
      icon: "solar:check-circle-bold",
      disabled: loading,
      onClick: (skin) => void applyLocalSkin(skin),
    },
    {
      id: "edit",
      label: t("skins.editProperties"),
      icon: "solar:pen-bold",
      onClick: (skin) => startEditSkin(skin),
    },
    {
      id: "delete",
      label: t("skins.deleteSkin"),
      icon: "solar:trash-bin-trash-bold",
      destructive: true,
      separator: true,
      onClick: (skin) => void handleDeleteSkin(skin.id, skin.name),
    },
  ];
  const isSavedInGame = (skin: MinecraftSkin) => inGameSkins.includes(skin);
  const { menu: skinMenu, open: openMenu, close: closeSkinMenu } = useCardContextMenu<MinecraftSkin>();
  const openMenuItems =
    skinMenu && isSavedInGame(skinMenu.target)
      ? skinMenuItems.filter((item) => item.id === "apply")
      : skinMenuItems;
  const openSkinMenu = useCallback(
    (skin: MinecraftSkin, event: React.MouseEvent) => openMenu(skin, event),
    [openMenu],
  );

  // Add skin button
  const addSkinButton = (
    <button
      onClick={() => startEditSkin(null)}
      className="flex items-center gap-2 px-4 py-2 bg-black/30 hover:bg-black/40 text-white/70 hover:text-white border border-white/10 hover:border-white/20 rounded-lg font-smallcaps text-base transition-all duration-200"
      title={t('skins.addSkin')}
      disabled={!activeAccount}
    >
      <div className="w-4 h-4 flex items-center justify-center">
        <Icon icon="solar:add-circle-bold" className="w-4 h-4" />
      </div>
      <span>{t('skins.addSkin')}</span>
    </button>
  );

  return (
    <div className="h-full flex flex-col overflow-hidden p-4 relative">
      <CardContextMenu menu={skinMenu} items={openMenuItems} onClose={closeSkinMenu} />
      {activeAccount && (
        <RailPanel>
          <SkinPanel
            skin={
              selectedLocalSkin
                ? {
                    textureUrl: `data:image/png;base64,${selectedLocalSkin.base64_data}`,
                    variant: selectedLocalSkin.variant,
                  }
                : currentTexture && {
                    textureUrl: currentTexture.url,
                    variant: currentTexture.variant,
                  }
            }
            applied={
              !selectedLocalSkin ||
              (isSkinApplied(selectedLocalSkin) && currentTexture?.variant === selectedLocalSkin.variant)
            }
            busy={loading && !!selectedLocalSkin}
            onApply={selectedLocalSkin ? () => void applyLocalSkin(selectedLocalSkin) : undefined}
          />
        </RailPanel>
      )}
      <div className="flex-1 overflow-y-auto no-scrollbar">
        {/* Search & Filters. Hidden while signed out: with no skins to search
            and the add button already gated, the bar is a row of dead controls
            above an empty page. */}
        {activeAccount && (
          <div className="mb-6 pb-4 border-b border-white/10 flex items-center gap-4">
            <div className="flex-1 min-w-0">
              <SearchWithFilters
                placeholder={t('skins.searchPlaceholder')}
                searchValue={search}
                onSearchChange={setSearch}
                onSearchEnter={() => {}}
              />
            </div>
            {addSkinButton}
          </div>
        )}

        {/* Content */}
        <div className={activeAccount ? "space-y-8" : "h-full"}>
        {accountLoading ? (
          <p className="text-white/70 font-smallcaps text-sm text-center py-4">
            {t('skins.loadingAccount')}
          </p>
        ) : !activeAccount ? (
          // Signed out wins over the error banner, and any error rides along
          // above it. The other way round the tab was a dead end: the banner
          // hid the sign-in button, so a failed attempt left no way to try
          // again without restarting the launcher.
          <div className="h-full flex flex-col">
            {accountError && (
              <StatusMessage
                type="error"
                className="font-smallcaps text-xs"
                message={t('skins.accountError', { error: accountError })}
              />
            )}
            <div className="flex-1">
              <SignedOutState
                icon="solar:emoji-funny-circle-bold"
                title={t('skins.signedOut.title')}
                description={t('skins.signedOut.description')}
              />
            </div>
          </div>
        ) : accountError ? (
          <StatusMessage
            type="error"
            className="font-smallcaps text-xs"
            message={t('skins.accountError', { error: accountError })}
          />
        ) : (
          <>
            <div className="space-y-5 text-center">
              {localSkinsLoading ? (
                <p className="text-white/70 font-smallcaps text-sm text-center py-4">
                  {t('skins.loadingSkins')}
                </p>
              ) : localSkinsError ? (
                <StatusMessage
                  type="error"
                  className="font-smallcaps text-xs"
                  message={localSkinsError}
                />
              ) : !localSkinsLoading &&
                allSkins.length > 0 &&
                filteredSkins.length === 0 &&
                !localSkinsError ? (
                <p className="text-white/70 italic font-smallcaps text-xs">
                  {t('skins.noSkinsMatchSearch')}
                </p>
              ) : (
                <div className="grid grid-cols-[repeat(auto-fill,minmax(145px,1fr))] gap-3">
                  <AddSkinCard
                    index={0}
                    onClick={() => startEditSkin(null, undefined)}
                  />
                  {filteredSkins.map((skin, index) => (
                    <SkinPreview
                      key={skin.id}
                      skin={skin}
                      index={index + 1}
                      loading={loading}
                      localSkinsLoading={localSkinsLoading}
                      selectedLocalSkin={selectedLocalSkin}
                      isApplied={isSkinApplied(skin)}
                      onClick={setSelectedLocalSkin}
                      onContextMenu={openSkinMenu}
                      savedInGame={isSavedInGame(skin)}
                      onEditSkin={isSavedInGame(skin) ? undefined : startEditSkin}
                      onDeleteSkin={isSavedInGame(skin) ? undefined : handleDeleteSkin}
                    />
                  ))}
                </div>
              )}
            </div>
          </>
        )}
        </div>

      </div>
    </div>
  );
}
