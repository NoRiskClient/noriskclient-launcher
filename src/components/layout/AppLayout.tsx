import { type ReactNode, useEffect, useRef, useState } from "react";
import { gsap } from "gsap";
import { Icon } from "@iconify/react";
import { WindowControls } from "../ui/WindowControls";

import { VerticalNavbar } from ".././navigation/VerticalNavbar";
import { UserProfileBar } from ".././header/UserProfileBar";
import { NavigationHistory } from "../ui/NavigationHistory";
import { useThemeStore } from "../../store/useThemeStore";
import { LauncherBackdrop, useLauncherSurface } from "./LauncherBackdrop";
import * as ConfigService from "../../services/launcher-config-service";
import { SocialsModal } from "../modals/SocialsModal";
import { AdRailLayout } from "../ads/AdRail";
import { AdConsentOverlay } from "../ads/AdConsentOverlay";
import { AdOptInDialog } from "../ads/AdOptInDialog";
import { useLauncherAdsStore } from "../../store/launcher-ads-store";
import { useMinecraftAuthStore } from "../../store/minecraft-auth-store";
// TODO: Re-enable when WebSocket is stable
import { useLiveConnection } from "../../hooks/useLiveConnection";
import { useFriendsStore } from "../../store/friends-store";
import { useClipsStore } from "../../store/clips-store";
import { closeClipEditorThen } from "../../services/clip-service";
import { useChatStore } from "../../store/chat-store";
import { checkUpdateAvailable, downloadAndInstallUpdate, getLauncherUpdate } from "../../services/nrc-service";
import type { LauncherUpdate } from "../../types/updater";
import { listen } from "@tauri-apps/api/event";
import { useUpdateReminder } from "../../hooks/use-update-reminder";
import { ProfileWizardV2Modal } from "../modals/ProfileWizardV2Modal";
import { ProfileSettingsModal } from "../modals/ProfileSettingsModal";
import { SettingsModal } from "../modals/SettingsModal";
import { ProfileDuplicateModal } from "../modals/ProfileDuplicateModal";
import { exit } from '@tauri-apps/plugin-process';
import { Tooltip } from "../ui/Tooltip";
import { HeaderInfoCarousel } from "../header/HeaderInfoCarousel";
import { toast } from 'react-hot-toast';
import { useTranslation } from "react-i18next";
import { parseErrorMessage } from "../../utils/error-utils";
import { isMobile } from "../../lib/platform";
import { McRealOverlay } from "../mcreal/McRealOverlay";
import { useMcRealOverlayStore } from "../../store/mcreal-overlay-store";
import { perAccount } from "../account/perAccount";

const AccountSocialsModal = perAccount(SocialsModal);

const updateTooltip = (update: LauncherUpdate) => {
  if (update.from_store) return 'header.update.tooltip_store';
  return update.ready ? 'header.update.tooltip_ready' : 'header.update.tooltip_available';
};

const appConfig = {
  version: "v0.5.22",
};

interface AppLayoutProps {
  children: ReactNode;
  activeTab: string;
  onNavChange: (tabId: string) => void;
}


export function AppLayout({
  children,
  activeTab,
  onNavChange,
}: AppLayoutProps) {
  const { t } = useTranslation();
  const launcherRef = useRef<HTMLDivElement>(null);
  const backgroundPatternRef = useRef<HTMLDivElement>(null);
  const { style: surfaceStyle, shouldShowEffects } = useLauncherSurface(activeTab);

  const mcRealOpen = useMcRealOverlayStore((state) => state.open);
  const closeMcReal = useMcRealOverlayStore((state) => state.hide);
  const clipsEnabled = useClipsStore((state) => state.enabled);
  const refreshClips = useClipsStore((state) => state.refresh);

  useEffect(() => {
    if (!isMobile) void refreshClips();
  }, [refreshClips]);

  const navItems = [
    { id: "play", icon: "solar:play-bold", label: t("nav.play") },
    { id: "profiles", icon: "solar:user-id-bold", label: t("nav.profiles") },
    { id: "mods", icon: "solar:widget-bold", label: t("nav.mods") },
    { id: "skins", icon: "solar:emoji-funny-circle-bold", label: t("nav.skins") },
    { id: "capes", icon: "solar:shop-bold", label: t("nav.capes") },
    ...(clipsEnabled
      ? [{ id: "clips", icon: "solar:videocamera-record-bold", label: t("nav.clips") }]
      : []),
    // DISABLED: Advent Calendar (seasonal feature)
    // { id: "advent-calendar", icon: "solar:gift-bold", label: t("nav.advent") },
    { id: "settings", icon: "solar:settings-bold", label: t("nav.settings"), isAction: true },
  ];
  const { accentColor: themeAccentColor } = useThemeStore();
  const { loadCurrentUser, loadFriends, loadPendingRequests } = useFriendsStore();
  const { loadChats } = useChatStore();
  const refreshAds = useLauncherAdsStore((state) => state.refresh);
  const activeAccountId = useMinecraftAuthStore((state) => state.activeAccount?.id);

  useEffect(() => {
    void refreshAds();
  }, [refreshAds, activeAccountId]);

  useLiveConnection(activeAccountId);

  useEffect(() => {
    const initFriends = async () => {
      try {
        await loadCurrentUser();
        await loadFriends();
        await Promise.all([loadChats(), loadPendingRequests()]);
      } catch (e) {
        // Silently fail - user might not be logged in yet
      }
    };
    initFriends();
  }, []);



  useEffect(() => {
    const ctx = gsap.context(() => {
      gsap.from(launcherRef.current, {
        opacity: 0,
        scale: 0.95,
        duration: 0.8,
        ease: "power3.out",
      });

      if (backgroundPatternRef.current) {
        gsap.to(backgroundPatternRef.current, {
          backgroundPosition: "100% 100%",
          duration: 120,
          repeat: -1,
          ease: "none",
        });
      }
    });

    const quitListener = listen("quit_requested", () => {
      closeClipEditorThen(() => exit(0)).catch(() => exit(0));
    });
    quitListener.catch((error) => console.error("Failed to listen for quit:", error));

    return () => {
      quitListener.then((stop) => stop()).catch(() => {});
      ctx.revert();
    };
  }, []);


  return (
    <div
      ref={launcherRef}
      className="h-screen w-full bg-black/50 border-2 overflow-hidden relative isolate flex shadow-[0_0_25px_rgba(0,0,0,0.4)]"
      style={{
        ...surfaceStyle,
        borderColor: `${themeAccentColor.value}30`,
        boxShadow: `0 0 15px ${themeAccentColor.value}30, inset 0 0 10px ${themeAccentColor.value}20`,
      }}
    >
      <BorderGlowEffects accentColor={themeAccentColor.value} />
      {mcRealOpen && <McRealOverlay onClose={closeMcReal} />}

      <VerticalNavbar
        items={navItems}
        activeItem={activeTab}
        onItemClick={onNavChange}
        className="h-full border-r-2 z-10"
        version={appConfig.version}
      />

      <div className="flex-1 flex flex-col h-full overflow-hidden">
        <HeaderBar />

        <div className="flex-1 relative overflow-hidden">
          <LauncherBackdrop activeTab={activeTab} showEffects={shouldShowEffects} />

          <div className="relative z-10 h-full overflow-hidden custom-scrollbar">
            <AdRailLayout>{children}</AdRailLayout>
          </div>
        </div>
      </div>
      {/* Global Modals Portal */}
      <AccountSocialsModal />
      <ProfileWizardV2Modal />
      <ProfileSettingsModal />
      <SettingsModal />
      <ProfileDuplicateModal />
      <AdConsentOverlay />
      <AdOptInDialog />
    </div>
  );
}

function BorderGlowEffects({ accentColor }: { accentColor: string }) {
  return (
    <>
      <div
        className="absolute top-0 left-0 right-0 h-[2px]"
        style={{
          background: `linear-gradient(to right, transparent, ${accentColor}70, transparent)`,
        }}
      ></div>
      <div
        className="absolute bottom-0 left-0 right-0 h-[2px]"
        style={{
          background: `linear-gradient(to right, transparent, ${accentColor}70, transparent)`,
        }}
      ></div>
      <div
        className="absolute top-0 bottom-0 left-0 w-[2px]"
        style={{
          background: `linear-gradient(to bottom, transparent, ${accentColor}70, transparent)`,
        }}
      ></div>
      <div
        className="absolute top-0 bottom-0 right-0 w-[2px]"
        style={{
          background: `linear-gradient(to bottom, transparent, ${accentColor}70, transparent)`,
        }}
      ></div>
    </>
  );
}

function HeaderBar() {
  const { t } = useTranslation();
  const accentColor = useThemeStore((state) => state.accentColor);
  const [appVersion, setAppVersion] = useState<string | null>(null);
  const [availableUpdate, setAvailableUpdate] = useState<LauncherUpdate | null>(null);
  const [isUpdating, setIsUpdating] = useState(false);

  const handleUpdateClick = async () => {
    if (isUpdating) return; // Prevent multiple simultaneous downloads

    if (availableUpdate?.from_store) {
      downloadAndInstallUpdate().catch((err) => {
        toast.error(t('header.update.failed', { error: parseErrorMessage(err) }));
      });
      return;
    }

    setIsUpdating(true);
    try {
      await toast.promise(
        downloadAndInstallUpdate(),
        {
          loading: t('header.update.downloading'),
          success: t('header.update.success'),
          error: (err) => t('header.update.failed', { error: parseErrorMessage(err) }),
        }
      );
    } catch (error) {
      console.error("Failed to download and install update:", error);
      // Toast error is already handled by the promise toast
    } finally {
      setIsUpdating(false);
    }
  };

  useEffect(() => {
    const fetchVersion = async () => {
      try {
        const fetchedVersion = await ConfigService.getAppVersion();
        setAppVersion(fetchedVersion);
      } catch (error) {
        console.error("Failed to fetch app version:", error);
        setAppVersion("?.?.?");
      }
    };

  const checkForUpdates = async () => {
    try {
      const ready = await getLauncherUpdate();
      if (ready) {
        setAvailableUpdate(ready);
        return;
      }
      const updateInfo = await checkUpdateAvailable();
      if (updateInfo) {
        setAvailableUpdate((current) => current ?? { ...updateInfo, ready: false });
      }
    } catch (error) {
      console.error("Failed to check for updates:", error);
      // Don't show error to user, just silently fail
    }
  };

    fetchVersion();
    checkForUpdates();

    const unlisten = listen<LauncherUpdate>("launcher_update", (event) => {
      setAvailableUpdate(event.payload);
    });

    return () => {
      unlisten.then((stop) => stop());
    };
  }, []);

  useUpdateReminder(availableUpdate, handleUpdateClick);

  return (
    <div
      className="flat-surface h-20 flex-shrink-0 border-b-2 flex items-center justify-between px-8 z-10"
      style={{
        borderColor: `${accentColor.value}40`,
        backgroundColor: `rgba(${Number.parseInt(accentColor.value.slice(1, 3), 16)}, ${Number.parseInt(
          accentColor.value.slice(3, 5),
          16,
        )}, ${Number.parseInt(accentColor.value.slice(5, 7), 16)}, 0.01)`,
      }}
      data-tauri-drag-region
    >
      <div className="flex shrink-0 items-center gap-4" data-tauri-drag-region>
        <NavigationHistory />

        <div className="flex flex-col items-start">
          <div className="flex items-center gap-3">
            <h1
              className="font-smallcaps text-2xl tracking-wider font-bold text-shadow"
              data-tauri-drag-region
            >
              NoRiskClient
            </h1>
            {availableUpdate && (
              <Tooltip content={isUpdating ? t('header.update.tooltip_updating') : t(updateTooltip(availableUpdate), { version: availableUpdate.version })}>
                <div
                  className={isUpdating ? 'cursor-not-allowed opacity-50' : 'cursor-pointer'}
                  onClick={handleUpdateClick}
                >
                  <Icon
                    icon={isUpdating ? "solar:download-minimalistic-bold" : "solar:download-minimalistic-bold"}
                    className={`w-6 h-6 transition-colors ${isUpdating ? 'animate-pulse' : ''}`}
                    style={{
                      color: accentColor.value,
                    }}
                  />
                </div>
              </Tooltip>
            )}
          </div>
          <HeaderInfoCarousel version={appVersion} />
        </div>
      </div>

      <div className="flex min-w-0 items-center gap-4">
        <UserProfileBar className="min-w-0" />

        <WindowControls className="ml-4 shrink-0" />
      </div>
    </div>
  );
}

