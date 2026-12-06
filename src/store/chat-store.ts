import { create } from 'zustand';
import { invoke } from '@tauri-apps/api/core';
import type { CallCard } from '../lib/voice-call';

export interface ChatParticipant {
  userId: string;
  joinedAt: number;
  role?: string;
}

export interface ChatMessageReaction {
  emoji: string;
  reactor: string;
}

export interface ChatMessage {
  _id: string;
  chatId: string;
  senderId: string;
  content: string;
  relatesTo?: string;
  createdAt?: number;
  sentAt?: number;
  receivedAt?: number;
  readAt?: number;
  editedAt?: number;
  deletedAt?: number;
  reactions: ChatMessageReaction[];
  timestamp?: number;
  card?: CallCard | { type: string };
}

export interface ComputedChat {
  _id: string;
  participants: ChatParticipant[];
  type?: string;
  name?: string;
  timestamp?: number;
  groupAvatarUrl?: string;
  unreadMessages: number;
  latestMessage?: ChatMessage;
}

export function messageTime(message: Pick<ChatMessage, 'createdAt' | 'sentAt' | 'timestamp'> | undefined): number {
  if (!message) return 0;
  return message.createdAt || message.sentAt || message.timestamp || 0;
}

export type ReadUpTo = Record<string, number>;

const READ_KEY = 'norisk-chat-read';

function loadReadUpTo(): ReadUpTo {
  try {
    const value = JSON.parse(localStorage.getItem(READ_KEY) ?? '{}');
    return value && typeof value === 'object' ? value : {};
  } catch {
    return {};
  }
}

function saveReadUpTo(readUpTo: ReadUpTo) {
  try {
    localStorage.setItem(READ_KEY, JSON.stringify(readUpTo));
  } catch {
  }
}

export function visibleUnread(chat: ComputedChat, me: string | undefined, readUpTo: ReadUpTo): number {
  const count = chat.unreadMessages || 0;
  if (count <= 0) return 0;
  const latest = chat.latestMessage;
  if (!latest || latest.deletedAt) return 0;
  if (me && latest.senderId?.toLowerCase() === me.toLowerCase()) return 0;
  const seen = readUpTo[chat._id];
  if (seen !== undefined && messageTime(latest) <= seen) return 0;
  return count;
}

interface ChatState {
  chats: ComputedChat[];
  error: string | null;
  readUpTo: ReadUpTo;

  loadChats: () => Promise<void>;
  markChatRead: (chatId: string, upTo: number) => void;
  setLatestMessage: (chatId: string, message: ChatMessage) => void;
}

export const useChatStore = create<ChatState>((set, get) => ({
  chats: [],
  error: null,
  readUpTo: loadReadUpTo(),

  loadChats: async () => {
    try {
      const chats = await invoke<ComputedChat[]>('get_private_chats');
      set({ chats });
    } catch (e) {
      set({ error: String(e) });
    }
  },

  markChatRead: (chatId: string, upTo: number) => {
    const seen = get().readUpTo[chatId];
    if (seen !== undefined && seen >= upTo) return;
    const readUpTo = { ...loadReadUpTo(), [chatId]: upTo };
    saveReadUpTo(readUpTo);
    set({ readUpTo });
  },

  setLatestMessage: (chatId: string, message: ChatMessage) => {
    set((s) => ({
      chats: s.chats.map((c) =>
        c._id === chatId && messageTime(message) >= messageTime(c.latestMessage)
          ? { ...c, latestMessage: message }
          : c,
      ),
    }));
  },
}));

window.addEventListener('storage', (event) => {
  if (event.key === READ_KEY) useChatStore.setState({ readUpTo: loadReadUpTo() });
});

export const findPrivateChat = (chats: ComputedChat[], friendUuid: string) => {
  const friend = friendUuid.toLowerCase();
  return chats.find(
    (chat) => chat.participants.length === 2 && chat.participants.some((p) => p.userId.toLowerCase() === friend),
  );
};
