import { useGlobalModalStore } from "../hooks/useGlobalModal";
import { useMinecraftAuthStore } from "../store/minecraft-auth-store";
import { LoginRequiredModal } from "../components/modals/LoginRequiredModal";

const LOGIN_REQUIRED_MODAL_ID = "login-required";

interface RequireAccountOptions {
  profileName?: string;
  onAuthenticated?: () => void;
}

export function requireMinecraftAccount(options: RequireAccountOptions = {}): boolean {
  if (useMinecraftAuthStore.getState().activeAccount) return true;

  openLoginRequiredPrompt(options);
  return false;
}

export function openLoginRequiredPrompt(options: RequireAccountOptions = {}): void {
  const { openModal, closeModal } = useGlobalModalStore.getState();
  openModal(
    LOGIN_REQUIRED_MODAL_ID,
    <LoginRequiredModal
      profileName={options.profileName}
      onClose={() => closeModal(LOGIN_REQUIRED_MODAL_ID)}
      onAuthenticated={options.onAuthenticated}
    />,
  );
}
