import { invoke } from "@tauri-apps/api/core";

export const openFriendsWindow = (): Promise<void> => invoke("open_friends_window");
