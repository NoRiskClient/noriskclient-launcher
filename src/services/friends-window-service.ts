import { invoke } from "@tauri-apps/api/core";

export const openFriendsWindow = (): Promise<void> => invoke("open_friends_window");

export const openChatWindow = (friendUuid: string): Promise<void> => invoke("open_chat_window", { friendUuid });
