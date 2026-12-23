import { useCallback, useEffect, useRef, useState } from "react";
import { gsap } from "gsap";
import type { Profile, ProfilePatch } from "../../types/profile";
import { GeneralSettingsTab } from "./settings/GeneralSettingsTab";
import { InstallationSettingsTab } from "./settings/InstallationSettingsTab";
import { JavaSettingsTab } from "./settings/JavaSettingsTab";
import { WindowSettingsTab } from "./settings/WindowSettingsTab";
import { NRCTab } from "./settings/NRCTab";
import { SymlinkSettingsTab } from "./settings/SymlinkSettingsTab";
import { GameOptionsTab } from "./settings/GameOptionsTab";

import { useProfileStore } from "../../store/profile-store";
import * as ProfileService from "../../services/profile-service";
import { logError } from "../../utils/logging-utils";
import { SettingsShell } from "../ui/settings/SettingsShell";
import { useThemeStore } from "../../store/useThemeStore";
import { useGameOptions } from "../../hooks/useGameOptions";
import { toast } from "react-hot-toast";
import { useTranslation } from "react-i18next";
import { parseErrorMessage } from "../../utils/error-utils";
import { applyPatch, mergePatches } from "../../utils/profile-patch";

interface ProfileSettingsProps {
  profile: Profile;
  onClose: () => void;
}

type SettingsTab =
  | "general"
  | "installation"
  | "java"
  | "window"
  | "gameOptions"
  | "nrc"
  | "symlinks";

export function ProfileSettings({ profile, onClose }: ProfileSettingsProps) {
  const { t } = useTranslation();
  const { patchProfile, deleteProfile } = useProfileStore();
  const [activeTab, setActiveTab] = useState<SettingsTab>("general");
  const [editedProfile, setEditedProfile] = useState<Profile>({ ...profile });
  const [currentProfile, setCurrentProfile] = useState<Profile>({ ...profile });
  const [isDeleting, setIsDeleting] = useState(false);
  const [systemRam, setSystemRam] = useState<number>(8192);
  const [recommendedRam, setRecommendedRam] = useState<number>(4096);
  const [refreshTrigger, setRefreshTrigger] = useState(0);
  const contentRef = useRef<HTMLDivElement>(null);
  const sidebarRef = useRef<HTMLDivElement>(null);
  const isBackgroundAnimationEnabled = useThemeStore(
    (state) => state.isBackgroundAnimationEnabled,
  );

  const gameOptions = useGameOptions(profile.id);

  const [tempRamMb, setTempRamMb] = useState(profile.settings?.memory?.max ?? 0);

  useEffect(() => {
    ProfileService.getSystemRamMb()
      .then((ram) => setSystemRam(ram))
      .catch((err) => {
        logError(`Failed to get system RAM: ${err}`);
      });

    ProfileService.getDefaultMemoryMaxMb()
      .then((recommended) => {
        setRecommendedRam(recommended);
        setTempRamMb((current) => (current === 0 ? recommended : current));
      })
      .catch((err) => {
        logError(`Failed to get the recommended memory default: ${err}`);
        setTempRamMb((current) => (current === 0 ? 4096 : current));
      });
  }, []);

  useEffect(() => {
    if (isBackgroundAnimationEnabled && contentRef.current) {
      gsap.fromTo(
        contentRef.current,
        { opacity: 0, y: 20 },
        { opacity: 1, y: 0, duration: 0.3, ease: "power2.out" },
      );
    }
  }, [activeTab, isBackgroundAnimationEnabled]);

  useEffect(() => {
    if (isBackgroundAnimationEnabled && sidebarRef.current) {
      gsap.fromTo(
        sidebarRef.current,
        { opacity: 0, x: -20 },
        { opacity: 1, x: 0, duration: 0.4, ease: "power2.out" },
      );
    }
  }, [isBackgroundAnimationEnabled]);

  useEffect(() => {
    setTempRamMb(profile.settings?.memory?.max ?? recommendedRam);
  }, [profile]);

  const pendingPatch = useRef<ProfilePatch>({});
  const saveTimer = useRef<ReturnType<typeof setTimeout>>();

  const flushPatch = useCallback(async () => {
    clearTimeout(saveTimer.current);
    const patch = pendingPatch.current;
    pendingPatch.current = {};
    if (Object.keys(patch).length === 0) return;
    try {
      await patchProfile(profile.id, patch);
      setRefreshTrigger((prev) => prev + 1);
    } catch (err) {
      logError(`Failed to save profile ${profile.id}: ${err}`);
      toast.error(t("profiles.settings.saveError"));
    }
  }, [patchProfile, profile.id, t]);

  const updateProfileData = useCallback((patch: ProfilePatch, delayMs = 0) => {
    setEditedProfile((prev) => applyPatch(prev, patch));
    pendingPatch.current = mergePatches(pendingPatch.current, patch);
    clearTimeout(saveTimer.current);
    saveTimer.current = setTimeout(flushPatch, delayMs);
  }, [flushPatch]);

  useEffect(() => () => void flushPatch(), [flushPatch]);

  const handleRefresh = async () => {
    try {
      const updatedProfile = await ProfileService.getProfile(profile.id);
      setCurrentProfile(updatedProfile);
      setEditedProfile(updatedProfile);
      
      // Update the global store as well to sync with ProfilesTab
      useProfileStore.getState().refreshSingleProfileInStore(updatedProfile);
      
      return updatedProfile;
    } catch (error) {
      console.error("Failed to refresh profile:", error);
      throw error;
    }
  };

  const handleDelete = async () => {
    try {
      setIsDeleting(true);
      const deletePromise = deleteProfile(profile.id);

      toast
        .promise(deletePromise, {
          loading: t('profiles.deletingProfile', { name: profile.name }),
          success: () => {
            onClose();
            return t('profiles.deleteSuccess', { name: profile.name });
          },
          error: (err) => {
            const errorMessage =
              parseErrorMessage(err);
            return t('profiles.deleteError', { error: errorMessage });
          },
        })
        .finally(() => {
          setIsDeleting(false);
        });
    } catch (err) {
      console.error("Error during delete initiation:", err);
      const errorMessage = parseErrorMessage(err);
      toast.error(t('profiles.deleteInitError', { error: errorMessage }));
      setIsDeleting(false);
    }
  };

  const tabConfig = [
    { id: "general", label: t('profiles.settings.general'), icon: "solar:settings-bold" },
    { id: "installation", label: t('profiles.settings.installation'), icon: "solar:download-bold" },
    { id: "java", label: t('profiles.settings.javaMemory'), icon: "solar:code-bold" },
    { id: "window", label: t('profiles.settings.window'), icon: "solar:widget-bold" },
    { id: "gameOptions", label: t('profiles.settings.gameOptions'), icon: "solar:tuning-bold" },
    { id: "nrc", label: t('profiles.settings.nrc'), icon: "solar:gamepad-bold" },
    { id: "symlinks", label: t('profiles.settings.symlinks'), icon: "solar:link-bold" },
  ];

  const renderTabContent = (tab: string) => {
    switch (tab) {
      case "general":
        return (
          <GeneralSettingsTab
            profile={currentProfile}
            editedProfile={editedProfile}
            updateProfile={updateProfileData}
            onDelete={handleDelete}
            isDeleting={isDeleting}
            onRefresh={handleRefresh}
          />
        );
      case "installation":
        return (
          <InstallationSettingsTab
            profile={profile}
            editedProfile={editedProfile}
            updateProfile={updateProfileData}
            refreshTrigger={refreshTrigger}
          />
        );
      case "java":
        return (
          <JavaSettingsTab
            editedProfile={editedProfile}
            updateProfile={updateProfileData}
            systemRam={systemRam}
            recommendedRam={recommendedRam}
            tempRamMb={tempRamMb}
            setTempRamMb={setTempRamMb}
          />
        );
      case "window":
        return (
          <WindowSettingsTab
            editedProfile={editedProfile}
            updateProfile={updateProfileData}
          />
        );
      case "gameOptions":
        return <GameOptionsTab profileId={profile.id} editor={gameOptions} />;
      case "nrc":
        return (
          <NRCTab
            profile={profile}
            editedProfile={editedProfile}
            updateProfile={updateProfileData}
            onRefresh={handleRefresh}
          />
        );

      case "symlinks":
        return (
          <SymlinkSettingsTab
            editedProfile={editedProfile}
            allProfiles={useProfileStore.getState().profiles}
          />
        );
      default:
        return null;
    }
  };

  const handleTabClick = (tabId: string) => {
    if (activeTab !== tabId) {
      if (isBackgroundAnimationEnabled && contentRef.current) {
        gsap.to(contentRef.current, {
          opacity: 0,
          y: 20,
          duration: 0.2,
          ease: "power2.in",
          onComplete: () => setActiveTab(tabId as SettingsTab),
        });
      } else {
        setActiveTab(tabId as SettingsTab);
      }
    }
  };

  return (
    <SettingsShell
      title={t('profiles.settings.title', { name: profile.name })}
      onClose={onClose}
      tabs={tabConfig}
      activeTab={activeTab}
      onSelectTab={handleTabClick}
      sidebarRef={sidebarRef}
      contentRef={contentRef}
      renderTab={renderTabContent}
    />
  );
}
