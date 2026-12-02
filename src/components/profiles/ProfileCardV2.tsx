import { useState, useEffect, useRef } from "react";
import { useNavigate } from "react-router-dom";

import type { Profile } from "../../types/profile";
import { ProfileIconV2 } from "./ProfileIconV2";
import { toast } from "react-hot-toast";
import { ProfileActionButtons, type ProfileActionButton } from "../ui/ProfileActionButtons";
import { SettingsContextMenu, menuBelow, type ContextMenuItem } from "../ui/SettingsContextMenu";
import { Icon } from "@iconify/react";
import { useProfileSettingsStore } from "../../store/profile-settings-store";
import { useProfileDuplicateStore } from "../../store/profile-duplicate-store";
import { useThemeStore } from "../../store/useThemeStore";
import { useGlobalModal } from "../../hooks/useGlobalModal";
import { ExportProfileModal } from "./ExportProfileModal";
import { useProfileLaunch } from "../../hooks/useProfileLaunch.tsx";
import { Tooltip } from "../ui/Tooltip";
import { useProfileStore } from "../../store/profile-store";
import { useMinecraftAuthStore } from "../../store/minecraft-auth-store";
import { usePlayerAvatar } from "../../hooks/usePlayerAvatar";
import { parseMotdToHtml } from "../../utils/motd-utils";
import { useTranslation } from "react-i18next";
import { usePinnedProfilesStore } from "../../store/usePinnedProfilesStore";
import { useResolvedLoaderVersion } from "../../hooks/useResolvedLoaderVersion";
import { loaderIconSrc } from "../../lib/loader-icons";
import { ProfileCardBackdrop } from "./ProfileCardBackdrop";
import { CardBackgroundPicker } from "./CardBackgroundPicker";

function TemporaryTag() {
  const { t } = useTranslation();
  return (
    <span className="flex-shrink-0 rounded border border-white/15 bg-white/10 px-1.5 py-0.5 font-minecraft text-xs text-white/60 normal-case">
      {t("profiles.card.temporary")}
    </span>
  );
}

// Custom JSX component for tooltip content
function StandardVersionTooltipContent() {
  const { t } = useTranslation();
  return (
    <div className="space-y-3">
      <div className="text-left">
        <div className="text-sm leading-relaxed text-white">
          {t('profiles.card.standardVersionInfo')}
        </div>
      </div>
      <div className="flex items-start gap-2">
        <Icon icon="solar:lightbulb-bold" className="text-yellow-400 text-base flex-shrink-0" />
        <div className="text-gray-300 text-xs leading-snug italic">
          <span className="text-yellow-300 font-medium">{t('profiles.card.tip')}:</span> {t('profiles.card.createOwnProfiles')}
        </div>
      </div>
    </div>
  );
}

interface ProfileCardV2Props {
  profile: Profile;
  onPlay?: (profile: Profile) => void;
  onSettings?: (profile: Profile) => void;
  onMods?: (profile: Profile) => void;
  onDelete?: (profileId: string, profileName: string) => void;
  onOpenFolder?: (profile: Profile) => void;
  layoutMode?: "list" | "grid" | "compact";
  variant?: "default" | "3d";
}

function IconLaunchButton({ launching, onLaunch }: { launching: boolean; onLaunch: () => void }) {
  const { t } = useTranslation();
  const label = launching ? t('profiles.stop') : t('profiles.play');
  return (
    <button
      type="button"
      title={label}
      onClick={(e) => {
        e.stopPropagation();
        onLaunch();
      }}
      className={`absolute inset-0 z-20 flex items-center justify-center bg-black/55 text-white transition-opacity ${launching ? "opacity-100" : "opacity-0 hover:opacity-100 focus-visible:opacity-100"}`}
    >
      <Icon icon={launching ? "solar:stop-bold" : "solar:play-bold"} className="w-1/2 h-1/2 max-w-8 max-h-8" />
    </button>
  );
}

function PinnedMark() {
  return (
    <Icon
      icon="solar:pin-bold"
      className="absolute top-1 left-1 z-10 w-4 h-4 text-white pointer-events-none drop-shadow-[0_1px_2px_rgba(0,0,0,0.9)] transition-opacity group-hover:opacity-50"
    />
  );
}

export function ProfileCardV2({
  profile,
  onPlay,
  onSettings,
  onMods,
  onDelete,
  onOpenFolder,
  layoutMode = "list",
  variant = "default",
}: ProfileCardV2Props) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const [isHovered, setIsHovered] = useState(false);
  const accentColor = useThemeStore((state) => state.accentColor);
  const { openContextMenuId, setOpenContextMenuId } = useThemeStore();
  
  // Settings context menu state
  const [isContextMenuOpen, setIsContextMenuOpen] = useState(false);
  const contextMenuId = `profile-${profile.id}`;
  const [contextMenuPosition, setContextMenuPosition] = useState({ x: 0, y: 0 });
  const settingsButtonRef = useRef<HTMLButtonElement>(null);

  const { isPinned, togglePin } = usePinnedProfilesStore();
  const pinned = isPinned(profile.id);
  const temporary = profile.is_temporary === true;

  // Profile settings store
  const { openModal } = useProfileSettingsStore();
  
  // Profile duplicate store
  const { openModal: openDuplicateModal } = useProfileDuplicateStore();

  // Global modal system
  const { showModal, hideModal } = useGlobalModal();

  const resolvedLoaderVersion = useResolvedLoaderVersion(profile);

  // Get accounts from Minecraft Auth Store
  const accounts = useMinecraftAuthStore((state) => state.accounts);
  
  // Find preferred account if one is set
  const preferredAccount = profile.preferred_account_id 
    ? accounts.find(acc => acc.id === profile.preferred_account_id)
    : null;

  // Load preferred account avatar
  const preferredAccountAvatarUrl = usePlayerAvatar({
    uuid: preferredAccount?.id,
    overlay: true,
  });

  // Settings context menu items
  const contextMenuItems: ContextMenuItem[] = [
    {
      id: "pin",
      label: pinned ? t('profiles.unpin') : t('profiles.pin'),
      icon: pinned ? "solar:pin-bold-duotone" : "solar:pin-bold",
      onClick: (profile) => togglePin(profile.id),
    },
    {
      id: "edit",
      label: t('profiles.editProfile'),
      icon: "solar:settings-bold",
      onClick: (profile) => {
        console.log("Edit Profile clicked for:", profile.name);
        openModal(profile);
      },
    },
    {
      id: "card-background",
      label: t('profiles.cardBackground.menu'),
      icon: "solar:gallery-bold",
      onClick: (profile) => {
        showModal(`card-background-${profile.id}`, (
          <CardBackgroundPicker profile={profile} onClose={() => hideModal(`card-background-${profile.id}`)} />
        ));
      },
    },
    {
      id: "duplicate",
      separator: true,
      label: t('profiles.duplicate'),
      icon: "solar:copy-bold",
      onClick: (profile) => {
        console.log("Duplicate Profile clicked for:", profile.name);
        openDuplicateModal(profile);
      },
    },
    {
      id: "export",
      label: t('profiles.export'),
      icon: "solar:download-bold",
      onClick: (profile) => {
        showModal(`export-profile-${profile.id}`, (
          <ExportProfileModal
            profile={profile}
            isOpen={true}
            onClose={() => hideModal(`export-profile-${profile.id}`)}
          />
        ));
      },
    },
    ...(profile.modpack_info?.source ? [{
      id: "switch_modpack",
      label: t('profiles.modpackVersions'),
      icon: "solar:refresh-circle-bold",
      onClick: (profile) => {
        console.log("Switch modpack version for profile:", profile.name);
        if (profile.modpack_info?.source) {
          // Import ModpackVersionsModal dynamically to avoid circular imports
          import("../modals/ModpackVersionsModal").then(({ ModpackVersionsModal }) => {
            showModal(`modpack-versions-${profile.id}`, (
              <ModpackVersionsModal
                isOpen={true}
                onClose={() => hideModal(`modpack-versions-${profile.id}`)}
                versions={null}
                modpackName={profile.name}
                profileId={profile.id}
                onSwitchComplete={async () => {
                  console.log("Modpack version switched successfully for:", profile.name);
                  // Refresh profiles to ensure the profile prop is updated
                  try {
                    const { fetchProfiles } = useProfileStore.getState();
                    await fetchProfiles();
                  } catch (err) {
                    console.error("Failed to refresh profiles after modpack switch:", err);
                  }
                }}
              />
            ));
          });
        }
      },
    }] : []),
    {
      id: "open-folder",
      separator: true,
      label: t('profiles.openFolder'),
      icon: "solar:folder-bold",
      onClick: (profile) => {
        if (onOpenFolder) {
          onOpenFolder(profile);
        } else {
          toast.success(t('profiles.toast.opening_folder', { name: profile.name }));
          console.log("Opening folder for profile:", profile.name);
        }
      },
    },
    {
      id: "delete",
      separator: true,
      label: t('profiles.delete'),
      icon: "solar:trash-bin-trash-bold",
      destructive: true,
      onClick: (profile) => {
        if (onDelete) {
          onDelete(profile.id, profile.name);
        } else {
          toast.error(t('profiles.toast.delete_fallback', { name: profile.name }));
          console.log("Deleting profile:", profile.name);
        }
      },
    },
  ];

  // Profile launch hook
  const { isLaunching, statusMessage, handleLaunch } = useProfileLaunch({
    profileId: profile.id,
    onLaunchSuccess: () => {
      console.log("Profile launched successfully:", profile.name);
    },
    onLaunchError: (error) => {
      console.error("Profile launch error:", error);
    },
    skipLastPlayedUpdate: variant === "3d", // Skip for featured profiles in 3D mode
  });



  // Close this menu if another context menu opens globally
  useEffect(() => {
    if (openContextMenuId && openContextMenuId !== contextMenuId && isContextMenuOpen) {
      setIsContextMenuOpen(false);
    }
  }, [openContextMenuId, contextMenuId, isContextMenuOpen]);







  // Get mod loader icon - reused from ProfileCard.tsx
  const getModLoaderIcon = () => loaderIconSrc(profile.loader);

  // Get 3D styling for variant (matching Button.tsx exactly)
  const get3DStyling = () => {
    if (variant !== "3d") return {};

    const colors = {
      main: accentColor.value,
      light: accentColor.hoverValue || accentColor.value,
      dark: accentColor.value,
    };

    const shadowDepth = "short";

    const backgroundColor = isHovered ? `${colors.main}50` : `${colors.main}30`;
    const borderColor = isHovered ? colors.light : `${colors.main}80`;
    const borderBottomColor = isHovered ? colors.light : colors.dark;

    const part1Y = shadowDepth === "short" ? "4px" : "8px";
    const part2Y = shadowDepth === "short" ? "6px" : "10px";
    const part2Blur = shadowDepth === "short" ? "10px" : "15px";
    const boxShadow = `0 ${part1Y} 0 rgba(0,0,0,0.3), 0 ${part2Y} ${part2Blur} rgba(0,0,0,0.35), inset 0 1px 0 ${colors.light}40, inset 0 0 0 1px ${colors.main}20`;

    return {
      backgroundColor,
      border: "2px solid",
      borderBottom: "4px solid",
      borderColor,
      borderBottomColor,
      boxShadow,
      transform: isHovered ? "scale(1.02)" : "scale(1)",
      filter: isHovered ? "brightness(1.1)" : "brightness(1)",
      transition: "all 0.2s ease",
    };
  };

  // Format last played date
  const formatLastPlayed = (lastPlayed: string | null): string => {
    if (!lastPlayed) return t('profiles.card.neverPlayed');

    const date = new Date(lastPlayed);
    const now = new Date();
    const diffInMs = now.getTime() - date.getTime();
    const diffInMinutes = Math.floor(diffInMs / (1000 * 60));
    const diffInHours = Math.floor(diffInMinutes / 60);
    const diffInDays = Math.floor(diffInHours / 24);
    const diffInWeeks = Math.floor(diffInDays / 7);
    const diffInMonths = Math.floor(diffInDays / 30);
    const diffInYears = Math.floor(diffInDays / 365);

    if (diffInMinutes < 1) return t('profiles.card.justNow');
    if (diffInMinutes < 60) return t('profiles.card.minutesAgo', { count: diffInMinutes });
    if (diffInHours < 24) return t('profiles.card.hoursAgo', { count: diffInHours });
    if (diffInDays < 7) return t('profiles.card.daysAgo', { count: diffInDays });
    if (diffInWeeks < 4) return t('profiles.card.weeksAgo', { count: diffInWeeks });
    if (diffInMonths < 12) return t('profiles.card.monthsAgo', { count: diffInMonths });

    return t('profiles.card.yearsAgo', { count: diffInYears });
  };



  // Action button configuration
  const actionButtons: ProfileActionButton[] = [
    {
      id: "play",
      label: isLaunching ? t('profiles.stop') : t('profiles.play'),
      icon: isLaunching ? "solar:stop-bold" : "solar:play-bold",
      variant: isLaunching ? "destructive" : "primary",
      tooltip: isLaunching ? t('profiles.stopPlaying') : t('profiles.startPlaying'),
      onClick: (profile, e) => {
        if (onPlay) {
          onPlay(profile);
        } else {
          handleLaunch();
        }
      },
    },
    {
      id: "mods",
      label: "MODS",
      icon: "solar:box-bold",
      variant: "secondary",
      tooltip: t('profiles.manageMods'),
      onClick: (profile, e) => {
        if (onMods) {
          onMods(profile);
        } else {
          toast.success(t('profiles.toast.managing_mods', { name: profile.name }));
          console.log("Managing mods for profile:", profile.name);
        }
      },
    },
    {
      id: "settings",
      label: "SETTINGS",
      icon: "solar:settings-bold",
      variant: "icon-only",
      tooltip: t('profiles.profileOptions'),
             onClick: (profile, e) => {
         e.preventDefault();
         e.stopPropagation();
         
         // Close any other open context menus first
         if (openContextMenuId && openContextMenuId !== contextMenuId) {
           setOpenContextMenuId(null);
         }
         
         // Simple toggle like CustomDropdown
         const newState = !isContextMenuOpen;
         setIsContextMenuOpen(newState);
         setOpenContextMenuId(newState ? contextMenuId : null);
         
         // Calculate position when opening
         if (!isContextMenuOpen) {
           setContextMenuPosition(menuBelow(e.currentTarget));
         }
       },
    },
  ];

  if (layoutMode === "compact") {
    return (
      <div
        className="group relative flex flex-col gap-2 p-2.5 rounded-xl bg-black/20 border border-white/10 hover:border-white/25 hover:bg-white/5 transition-colors cursor-pointer"
        onMouseEnter={() => setIsHovered(true)}
        onMouseLeave={() => setIsHovered(false)}
        onClick={(e) => {
          const target = e.target as Element;
          if (target.closest("button")) return;
          if (onMods) onMods(profile);
          else navigate(`/profilesv2/${profile.id}`);
        }}
        onContextMenu={(e) => {
          e.preventDefault();
          e.stopPropagation();
          if (openContextMenuId && openContextMenuId !== contextMenuId) setOpenContextMenuId(null);
          setIsContextMenuOpen(true);
          setOpenContextMenuId(contextMenuId);
          setContextMenuPosition({ x: e.clientX, y: e.clientY });
        }}
      >
        <div className="relative aspect-square w-full rounded-lg overflow-hidden bg-black/30">
          <ProfileIconV2 profile={profile} size="lg" className="w-full h-full" />
            {pinned && !temporary && <PinnedMark />}
            {profile.is_standard_version && (
              <div className={`absolute top-1 z-10 ${pinned && !temporary ? "left-6" : "left-1"}`}>
                <Tooltip content={<StandardVersionTooltipContent />}>
                  <Icon icon="solar:star-bold" className="w-4 h-4 text-yellow-400 drop-shadow" />
                </Tooltip>
              </div>
            )}
            {preferredAccount && preferredAccountAvatarUrl && (
              <Tooltip content={t('profiles.launchWith', { account: preferredAccount.username })}>
                <img
                  src={preferredAccountAvatarUrl}
                  alt={preferredAccount.username}
                  className="absolute bottom-1.5 right-1.5 z-10 mc-head w-6 h-6 pointer-events-none transition-[filter] group-hover:brightness-50"
                  style={{ imageRendering: 'pixelated' }}
                />
              </Tooltip>
            )}
          {(isLaunching || isHovered) && (
            <button
              type="button"
              onClick={(e) => {
                e.stopPropagation();
                handleLaunch();
              }}
              className="absolute inset-0 flex items-center justify-center bg-black/50 text-white"
              title={isLaunching ? t('profiles.stop') : t('profiles.play')}
            >
              <Icon icon={isLaunching ? "solar:stop-bold" : "solar:play-bold"} className="w-10 h-10" />
            </button>
          )}
          <div className="absolute top-1.5 right-1.5 flex flex-col gap-1 opacity-0 group-hover:opacity-100 transition-opacity">
            <button
              ref={settingsButtonRef}
              type="button"
              data-action="settings"
              title={t('profiles.profileOptions')}
              onClick={(e) => {
                e.stopPropagation();
                if (openContextMenuId && openContextMenuId !== contextMenuId) setOpenContextMenuId(null);
                const open = !isContextMenuOpen;
                setIsContextMenuOpen(open);
                setOpenContextMenuId(open ? contextMenuId : null);
                if (open) {
                  setContextMenuPosition(menuBelow(e.currentTarget));
                }
              }}
              className="relative z-10 w-7 h-7 flex items-center justify-center rounded-md bg-black/60 hover:bg-black/80 text-white/80 hover:text-white border border-white/15"
            >
              <Icon icon="solar:settings-bold" className="w-3.5 h-3.5" />
            </button>
            <button
              type="button"
              title={t('profiles.manageMods')}
              onClick={(e) => {
                e.stopPropagation();
                if (onMods) onMods(profile);
                else navigate(`/profilesv2/${profile.id}`);
              }}
              className="relative z-10 w-7 h-7 flex items-center justify-center rounded-md bg-black/60 hover:bg-black/80 text-white/80 hover:text-white border border-white/15"
            >
              <Icon icon="solar:box-bold" className="w-3.5 h-3.5" />
            </button>
          </div>
        </div>
        <div className="min-w-0 px-0.5">
          <h3
            className="font-minecraft text-white text-base truncate normal-case"
            title={profile.name}
          >
            <span dangerouslySetInnerHTML={{ __html: parseMotdToHtml(profile.name) }} />
          </h3>
          {isLaunching ? (
            <p className="font-minecraft text-xs text-white/50 truncate">{statusMessage || t('profiles.card.starting')}</p>
          ) : (
            <p className="flex items-center gap-1 font-minecraft text-xs text-white/50 min-w-0">
              <img src={getModLoaderIcon()} alt={profile.loader || t('common.vanilla')} className="w-3 h-3 shrink-0 object-contain" />
              <span className="truncate">{profile.game_version}</span>
            </p>
          )}
        </div>
        <SettingsContextMenu
          target={profile}
          isOpen={isContextMenuOpen}
          position={contextMenuPosition}
          items={contextMenuItems}
          onClose={() => {
            setIsContextMenuOpen(false);
            setOpenContextMenuId(null);
          }}
          triggerButtonRef={settingsButtonRef}
          compact
        />
      </div>
    );
  }

    // Grid layout (more compact, similar to ProfileCard.tsx)
  if (layoutMode === "grid") {
    const loaderLabel =
      profile.loader === "vanilla"
        ? t('common.vanilla')
        : (resolvedLoaderVersion?.version || profile.loader_version || "").replace(/\s*\(stable\)\s*$/i, "");

    return (
      <div
        className={`group relative isolate h-28 rounded-lg overflow-hidden bg-black/20 border border-white/10 hover:border-white/20 transition-colors cursor-pointer ${temporary ? "opacity-60" : ""}`}
        onMouseEnter={() => setIsHovered(true)}
        onMouseLeave={() => setIsHovered(false)}
        onClick={(e) => {
          if ((e.target as Element).closest("button") || temporary) return;
          if (onMods) onMods(profile);
          else navigate(`/profilesv2/${profile.id}`);
        }}
        onContextMenu={(e) => {
          e.preventDefault();
          e.stopPropagation();
          if (openContextMenuId && openContextMenuId !== contextMenuId) setOpenContextMenuId(null);
          setIsContextMenuOpen(true);
          setOpenContextMenuId(contextMenuId);
          setContextMenuPosition({ x: e.clientX, y: e.clientY });
        }}
      >
        <ProfileCardBackdrop profile={profile} accent={accentColor.value} />

        <div className="absolute left-2.5 top-2.5 w-11 h-11 rounded-md overflow-hidden border-2 border-white/15 bg-neutral-950 shadow-lg">
          <ProfileIconV2 profile={profile} size="sm" className="!w-full !h-full" />
          {pinned && !temporary && <PinnedMark />}
          <IconLaunchButton launching={isLaunching} onLaunch={handleLaunch} />
        </div>

        {profile.is_standard_version && (
          <div className="absolute left-[2.6rem] top-1.5 z-20">
            <Tooltip content={<StandardVersionTooltipContent />}>
              <Icon icon="solar:star-bold" className="w-4 h-4 text-yellow-400 drop-shadow" />
            </Tooltip>
          </div>
        )}

        <div className="absolute right-2.5 top-2.5 z-20 flex items-center gap-1.5">
          {preferredAccount && preferredAccountAvatarUrl && (
            <Tooltip content={t('profiles.launchWith', { account: preferredAccount.username })}>
              <img
                src={preferredAccountAvatarUrl}
                alt={preferredAccount.username}
                className="w-7 h-7 mc-head shadow-lg"
                style={{ imageRendering: 'pixelated' }}
              />
            </Tooltip>
          )}
          {!temporary && (
            <ProfileActionButtons
              profile={profile}
              actions={actionButtons.filter((action) => action.id === "settings")}
              size="sm"
            />
          )}
        </div>

        <div className="absolute inset-x-0 bottom-0 flex items-end gap-3 px-2.5 pb-2">
          <div className="flex-1 min-w-0">
            <div className="flex items-center gap-2 min-w-0">
              <h3
                className="font-minecraft text-white text-base leading-tight normal-case truncate"
                style={{ textShadow: '0 2px 4px rgba(0,0,0,0.7)' }}
                title={profile.name}
              >
                <span dangerouslySetInnerHTML={{ __html: parseMotdToHtml(profile.name) }} />
              </h3>
              {temporary && <TemporaryTag />}
            </div>
            {isLaunching ? (
              <div className="font-minecraft text-xs text-white/70 truncate">{statusMessage || t('profiles.card.starting')}</div>
            ) : (
              <div className="flex items-center gap-2.5 font-minecraft text-xs text-white/70 whitespace-nowrap overflow-hidden" style={{ textShadow: '0 1px 2px rgba(0,0,0,0.5)' }}>
                <span className="flex items-center gap-1 shrink-0">
                  <img src="/icons/minecraft.png" alt="Minecraft" className="w-3 h-3 object-contain" />
                  {profile.game_version}
                </span>
                <span className="flex items-center gap-1 min-w-0">
                  <img src={getModLoaderIcon()} alt={profile.loader || t('common.vanilla')} className="w-3 h-3 object-contain" />
                  <span className="truncate">{loaderLabel}</span>
                </span>
                <span className="text-white/50 truncate">{formatLastPlayed(profile.last_played)}</span>
              </div>
            )}
          </div>
          <ProfileActionButtons
            profile={profile}
            actions={actionButtons.filter((action) => action.id === "play")}
            size="sm"
            className="shrink-0"
          />
        </div>

        <SettingsContextMenu
          target={profile}
          isOpen={isContextMenuOpen}
          position={contextMenuPosition}
          items={temporary ? contextMenuItems.filter((item) => item.id === "open-folder") : contextMenuItems}
          onClose={() => {
            setIsContextMenuOpen(false);
            setOpenContextMenuId(null);
          }}
          triggerButtonRef={settingsButtonRef}
          compact
        />
      </div>
    );
  }

  // List layout (original layout)
  return (
    <div
      className={`relative flex items-center gap-4 p-3 rounded-lg ${variant === "3d" ? "backdrop-blur-md" : "bg-black/20 border border-white/10 hover:border-white/20"} transition-all duration-200 cursor-pointer ${temporary ? "opacity-60" : ""}`}
      style={variant === "3d" ? get3DStyling() : {}}
      onMouseEnter={() => setIsHovered(true)}
      onMouseLeave={() => setIsHovered(false)}
      onClick={(e) => {
        // Don't trigger if clicking on action buttons
        const target = e.target as Element;
        if (e.target === e.currentTarget || !target.closest('button')) {
          if (variant === "3d") {
            // In 3D mode, launch the profile when clicking the card
            if (onPlay) {
              onPlay(profile);
            } else {
              handleLaunch();
            }
          } else if (!temporary) {
            if (onMods) {
              onMods(profile);
            } else {
              toast.success(t('profiles.toast.managing_mods', { name: profile.name }));
              console.log("Managing mods for profile:", profile.name);
            }
          }
        }
      }}
      onContextMenu={(e) => {
        e.preventDefault();
        e.stopPropagation();

        if (openContextMenuId && openContextMenuId !== contextMenuId) {
          setOpenContextMenuId(null);
        }
        setIsContextMenuOpen(true);
        setOpenContextMenuId(contextMenuId);

        setContextMenuPosition({
          x: e.clientX,
          y: e.clientY,
        });
      }}
    >
      {/* Profile Icon */}
      <div className="relative">
        <ProfileIconV2 profile={profile} size="md" />
        {pinned && !temporary && <PinnedMark />}
        <div className="absolute inset-0 overflow-hidden rounded-lg">
          <IconLaunchButton launching={isLaunching} onLaunch={handleLaunch} />
        </div>
        {profile.is_standard_version && (
          <div className="absolute -top-1 -right-1 z-10">
            <Tooltip content={<StandardVersionTooltipContent />}>
              <div className="flex items-center justify-center w-6 h-6 rounded-full ">
                <Icon icon="solar:star-bold" className="w-4 h-4 text-yellow-400" />
              </div>
            </Tooltip>
          </div>
        )}
      </div>

      {/* Profile Info */}
      <div className="flex-1 min-w-0">
        <div className="flex items-center gap-2 mb-1">
          <h3
            className="text-white font-minecraft text-sm whitespace-nowrap overflow-hidden text-ellipsis normal-case"
            style={{ textShadow: '0 2px 4px rgba(0,0,0,0.7)' }}
            title={profile.name}
          >
            <span dangerouslySetInnerHTML={{ __html: parseMotdToHtml(profile.name) }} />
          </h3>
          {temporary && <TemporaryTag />}
          {preferredAccount && (
            <Tooltip content={t('profiles.launchWith', { account: preferredAccount.username })}>
              <div className="flex items-center gap-1.5 text-white/60">
                {preferredAccountAvatarUrl && (
                  <img
                    src={preferredAccountAvatarUrl}
                    alt={preferredAccount.username}
                    className="w-5 h-5 rounded-sm pixelated flex-shrink-0"
                    style={{ imageRendering: 'pixelated' }}
                    onError={(e) => {
                      e.currentTarget.style.display = 'none';
                    }}
                  />
                )}
                <span className="truncate max-w-[100px] text-lg lowercase">{preferredAccount.username}</span>
              </div>
            </Tooltip>
          )}
        </div>
        
        {isLaunching ? (
          <div
            className="text-white/60 text-xs font-minecraft opacity-70 whitespace-nowrap overflow-hidden text-ellipsis max-w-full"
            style={{ textShadow: '0 1px 2px rgba(0,0,0,0.5)' }}
          >
            {statusMessage || t('profiles.card.starting')}
          </div>
        ) : (
          <div className="flex items-center gap-2 text-xs font-minecraft" style={{ textShadow: '0 1px 2px rgba(0,0,0,0.5)' }}>
          {/* Minecraft Version */}
          <div className="text-white/70 flex items-center gap-1">
            <img
              src="/icons/minecraft.png"
              alt="Minecraft"
              className="w-3 h-3 object-contain"
            />
            <span>{profile.game_version}</span>
          </div>
          
          <div className="w-px h-3 bg-white/30"></div>
          
          {/* Loader Version */}
          <div className="text-white/60 flex items-center gap-1">
            <img
              src={getModLoaderIcon()}
              alt={profile.loader || t('common.vanilla')}
              className="w-3 h-3 object-contain"
            />
            <span>
              {profile.loader === "vanilla"
                ? t('common.vanilla')
                : `${resolvedLoaderVersion?.version || profile.loader_version || t('common.unknown')}`
              }
            </span>
          </div>
          
          <div className="w-px h-3 bg-white/30"></div>
          
          {/* Last Played */}
          <div className="text-white/50">
            {formatLastPlayed(profile.last_played)}
          </div>
        </div>
        )}
      </div>

      {/* Action Buttons */}
      <ProfileActionButtons
        profile={profile}
        actions={temporary ? actionButtons.filter((action) => action.id === "play") : actionButtons}
        useFlexSpacer={true}
        flexSpacerAfterIndex={1}
      />

             {/* Settings Context Menu */}
       <SettingsContextMenu
         target={profile}
         isOpen={isContextMenuOpen}
         position={contextMenuPosition}
         items={temporary ? contextMenuItems.filter((item) => item.id === "open-folder") : contextMenuItems}
         onClose={() => {
           setIsContextMenuOpen(false);
           setOpenContextMenuId(null);
         }}
         compact
       />


    </div>
  );
}
