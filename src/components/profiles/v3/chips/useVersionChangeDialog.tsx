import { useEffect, useRef, useState } from "react";
import { useGlobalModal } from "../../../../hooks/useGlobalModal";
import { loadVersionChangePlan } from "../../../../services/version-change-service";
import type { Profile } from "../../../../types/profile";
import { parseErrorMessage } from "../../../../utils/error-utils";
import { VersionChangeModal, type ModCheck } from "../../../modals/VersionChangeModal";

interface VersionChangeDialogOptions {
  profile: Profile;
  saveGameVersion: (version: string) => Promise<void>;
  onModsChanged: () => void;
}

const checkMods = (profile: Profile, gameVersion: string): Promise<ModCheck> =>
  loadVersionChangePlan(profile, gameVersion).then(
    (plan) => ({ plan, error: null }),
    (err) => ({ plan: null, error: parseErrorMessage(err) }),
  );

export function useVersionChangeDialog({ profile, saveGameVersion, onModsChanged }: VersionChangeDialogOptions) {
  const { showModal, hideModal } = useGlobalModal();
  const [isChecking, setIsChecking] = useState(false);
  const isShown = useRef(true);

  useEffect(() => {
    isShown.current = true;
    return () => {
      isShown.current = false;
    };
  }, []);

  const openVersionChange = async (gameVersion: string) => {
    setIsChecking(true);
    const check = await checkMods(profile, gameVersion);
    if (!isShown.current) return;
    setIsChecking(false);

    const id = `version-change-${profile.id}`;
    showModal(id, (
      <VersionChangeModal
        profile={profile}
        gameVersion={gameVersion}
        check={check}
        saveGameVersion={saveGameVersion}
        onModsChanged={onModsChanged}
        onClose={() => hideModal(id)}
      />
    ));
  };

  return { isChecking, openVersionChange };
}
