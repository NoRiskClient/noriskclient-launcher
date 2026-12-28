import { useTranslation } from "react-i18next";
import type { Profile } from "../types/profile";
import type { ContextMenuItem } from "../components/ui/SettingsContextMenu";
import type { UnifiedModpackVersionsResponse } from "../types/unified";
import { CardBackgroundPicker } from "../components/profiles/CardBackgroundPicker";
import { ExportProfileModal } from "../components/profiles/ExportProfileModal";
import { ModpackVersionsModal } from "../components/modals/ModpackVersionsModal";
import { useGlobalModal } from "./useGlobalModal";
import { usePinnedProfilesStore } from "../store/usePinnedProfilesStore";
import { useProfileDuplicateStore } from "../store/profile-duplicate-store";
import { useProfileSettingsStore } from "../store/profile-settings-store";
import { useProfileStore } from "../store/profile-store";
import { openProfileFolder } from "../utils/open-profile-folder";
import { logError } from "../utils/logging-utils";

interface ProfileMenuActions {
  onDelete: (profile: Profile) => void;
  onEdit?: (profile: Profile) => void;
  modpackVersions?: UnifiedModpackVersionsResponse | null;
  onModpackSwitched?: () => void;
}

export function useProfileMenuItems(profile: Profile, actions: ProfileMenuActions): ContextMenuItem[] {
  const { t } = useTranslation();
  const { showModal, hideModal } = useGlobalModal();
  const { isPinned, togglePin } = usePinnedProfilesStore();
  const { openModal: openSettings } = useProfileSettingsStore();
  const { openModal: openDuplicate } = useProfileDuplicateStore();
  const pinned = isPinned(profile.id);

  const showOnce = (key: string, render: (close: () => void) => React.ReactNode) => {
    const id = `${key}-${profile.id}`;
    showModal(id, render(() => hideModal(id)));
  };

  return [
    {
      id: "pin",
      label: pinned ? t("profiles.unpin") : t("profiles.pin"),
      icon: pinned ? "solar:pin-bold-duotone" : "solar:pin-bold",
      onClick: () => togglePin(profile.id),
    },
    {
      id: "edit",
      label: t("profiles.editProfile"),
      icon: "solar:settings-bold",
      onClick: () => (actions.onEdit ?? openSettings)(profile),
    },
    {
      id: "card-background",
      label: t("profiles.cardBackground.menu"),
      icon: "solar:gallery-bold",
      onClick: () => showOnce("card-background", (close) => <CardBackgroundPicker profile={profile} onClose={close} />),
    },
    {
      id: "duplicate",
      separator: true,
      label: t("profiles.duplicate"),
      icon: "solar:copy-bold",
      onClick: () => openDuplicate(profile),
    },
    {
      id: "export",
      label: t("profiles.export"),
      icon: "solar:download-bold",
      onClick: () =>
        showOnce("export-profile", (close) => <ExportProfileModal profile={profile} isOpen={true} onClose={close} />),
    },
    ...(profile.modpack_info?.source
      ? [
          {
            id: "modpack-versions",
            label: t("profiles.modpackVersions"),
            icon: "solar:refresh-circle-bold",
            onClick: () =>
              showOnce("modpack-versions", (close) => (
                <ModpackVersionsModal
                  isOpen={true}
                  onClose={close}
                  versions={actions.modpackVersions ?? null}
                  modpackName={profile.name}
                  profileId={profile.id}
                  onSwitchComplete={async () => {
                    try {
                      await useProfileStore.getState().fetchProfiles();
                      actions.onModpackSwitched?.();
                    } catch (error) {
                      logError(`[ProfileMenu] Could not refresh profiles after a modpack switch: ${error}`);
                    }
                  }}
                />
              )),
          },
        ]
      : []),
    {
      id: "open-folder",
      separator: true,
      label: t("profiles.openFolder"),
      icon: "solar:folder-bold",
      onClick: () => openProfileFolder(profile.id),
    },
    {
      id: "delete",
      separator: true,
      label: t("profiles.delete"),
      icon: "solar:trash-bin-trash-bold",
      destructive: true,
      onClick: () => actions.onDelete(profile),
    },
  ];
}
