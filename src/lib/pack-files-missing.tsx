import { PackFilesMissingModal } from "../components/modals/PackFilesMissingModal";
import { useGlobalModalStore } from "../hooks/useGlobalModal";
import { acceptMissingPackFiles } from "../services/process-service";
import { useLaunchStateStore } from "../store/launch-state-store";
import { missingPackFiles } from "./launch-failure";

export function openPackFilesMissingPrompt(profileId: string, eventMessage: string): boolean {
  const files = missingPackFiles(eventMessage);
  if (!files) return false;

  const modalId = `pack-files-missing-${profileId}`;
  const { openModal, closeModal } = useGlobalModalStore.getState();
  const close = () => closeModal(modalId);
  const launchAgain = () => {
    close();
    useLaunchStateStore.getState().getProfileState(profileId).retryLaunch?.();
  };
  openModal(
    modalId,
    <PackFilesMissingModal
      files={files}
      onClose={close}
      onRetry={launchAgain}
      onStartAnyway={() => acceptMissingPackFiles(profileId, files).then(launchAgain)}
    />,
  );
  return true;
}
