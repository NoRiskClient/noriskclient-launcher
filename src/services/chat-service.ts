import { invoke } from "@tauri-apps/api/core";
import type { ChatMessage, ComputedChat, MessagePage, SyncedMessages } from "../store/chat-store";
import type { ImageUpload } from "../lib/chat-images";

export interface ChatCapabilities {
  images: boolean;
  actions: boolean;
}

export const getChatCapabilities = (): Promise<ChatCapabilities> => invoke("chat_capabilities");

export const getPrivateChats = (): Promise<ComputedChat[]> => invoke("get_private_chats");

export const getOrCreateChat = (friendUuid: string): Promise<ComputedChat> =>
  invoke("get_or_create_chat", { friendUuid });

export const getChatMessages = (chatId: string, cursor: string | null = null): Promise<MessagePage> =>
  invoke("get_chat_messages", { chatId, cursor });

export const getStoredMessages = (chatId: string): Promise<MessagePage | null> =>
  invoke("get_stored_messages", { chatId });

export const syncChatMessages = (chatId: string): Promise<SyncedMessages> => invoke("sync_chat_messages", { chatId });

export interface OutgoingChatMessage {
  content: string;
  replyTo: string | null;
  nonce: string;
}

export const sendChatMessage = (chatId: string, message: OutgoingChatMessage): Promise<ChatMessage> =>
  invoke("send_chat_message", { chatId, message });

export const sendChatImages = (
  chatId: string,
  message: OutgoingChatMessage,
  images: ImageUpload[],
): Promise<ChatMessage> => invoke("send_chat_images", { chatId, message, images });

export const editChatMessage = (messageId: string, content: string): Promise<ChatMessage> =>
  invoke("edit_chat_message", { messageId, content });

export const deleteChatMessage = (messageId: string): Promise<void> => invoke("delete_chat_message", { messageId });

export const setMessageReaction = (messageId: string, emoji: string, add: boolean): Promise<void> =>
  invoke(add ? "add_message_reaction" : "remove_message_reaction", { messageId, emoji });

export const sendTyping = (chatId: string): Promise<void> => invoke("send_typing_indicator", { chatId });

export const markChatRead = (chatId: string, messageId: string): Promise<void> =>
  invoke("mark_chat_read", { chatId, messageId });
