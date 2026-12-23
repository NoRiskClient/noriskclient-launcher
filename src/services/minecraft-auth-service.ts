import { invoke } from "@tauri-apps/api/core";
import type { MinecraftAccount } from "../types/minecraft";

export type UsernameAvailability = "AVAILABLE" | "DUPLICATE" | "NOT_ALLOWED";

export class MinecraftAuthService {
  static async beginLogin(): Promise<MinecraftAccount | null> {
    try {
      return await invoke<MinecraftAccount | null>("begin_login");
    } catch (error) {
      console.error("Failed to begin login:", error);
      throw error;
    }
  }

  static async reviewLogin(code: string): Promise<MinecraftAccount> {
    return invoke<MinecraftAccount>("review_login", { code });
  }

  static async isAwaitingUsername(): Promise<boolean> {
    return invoke<boolean>("is_awaiting_username");
  }

  static async checkUsername(username: string): Promise<UsernameAvailability> {
    return invoke<UsernameAvailability>("check_username", { username });
  }

  static async chooseUsername(username: string): Promise<MinecraftAccount> {
    return invoke<MinecraftAccount>("choose_username", { username });
  }

  static async cancelUsernameSetup(): Promise<void> {
    await invoke("cancel_username_setup");
  }

  static async removeAccount(accountId: string): Promise<void> {
    try {
      await invoke("remove_account", { accountId });
    } catch (error) {
      console.error("Failed to remove account:", error);
      throw error;
    }
  }

  static async moveAccount(accountId: string, toIndex: number): Promise<void> {
    await invoke("move_account", { accountId, toIndex });
  }

  static async getActiveAccount(): Promise<MinecraftAccount | null> {
    try {
      return await invoke<MinecraftAccount | null>("get_active_account");
    } catch (error) {
      console.error("Failed to get active account:", error);
      throw error;
    }
  }

  static async setActiveAccount(accountId: string): Promise<void> {
    try {
      await invoke("set_active_account", { accountId });
    } catch (error) {
      console.error("Failed to set active account:", error);
      throw error;
    }
  }

  static async getAccounts(): Promise<MinecraftAccount[]> {
    try {
      return await invoke<MinecraftAccount[]>("get_accounts");
    } catch (error) {
      console.error("Failed to get accounts:", error);
      throw error;
    }
  }

  static async cancelLogin(): Promise<void> {
    try {
      await invoke("cancel_login");
    } catch (error) {
      console.error("Failed to cancel login:", error);
      throw error;
    }
  }

  static async isFlatpak(): Promise<boolean> {
    try {
      return await invoke<boolean>("is_flatpak");
    } catch (error) {
      console.error("Failed to check Flatpak status:", error);
      return false;
    }
  }
}
