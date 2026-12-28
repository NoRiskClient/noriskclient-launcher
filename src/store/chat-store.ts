import { create } from 'zustand';
import { getPrivateChats } from '../services/chat-service';
import type { CallCard } from '../lib/voice-call';
import { accountScope, forgetOnSwitch } from '../lib/account-scope';

export interface ChatReaction {
  emoji: string;
  users: string[];
}

export interface ChatImage {
  url: string;
  previewUrl: string;
  width: number;
  height: number;
}

export interface ChatReply {
  id: string;
  senderId: string | null;
  content: string;
  deleted: boolean;
}

export interface ChatMessage {
  id: string;
  chatId: string;
  senderId: string;
  content: string;
  createdAt: number;
  editedAt: number | null;
  deleted: boolean;
  replyTo: ChatReply | null;
  reactions: ChatReaction[];
  images: ChatImage[];
  card: CallCard | { type: string } | null;
  nonce?: string;
}

export interface LastMessage {
  senderId: string;
  content: string;
  createdAt: number;
  deleted: boolean;
  imageCount: number;
  card: ChatMessage["card"];
}

export interface ComputedChat {
  id: string;
  members: string[];
  name: string | null;
  unread: number;
  lastMessage: LastMessage | null;
}

export interface MessagePage {
  messages: ChatMessage[];
  next: string | null;
}

export interface SyncedMessages extends MessagePage {
  older: ChatMessage[];
  reset: boolean;
}

export function messageTime(message: { createdAt: number } | null | undefined): number {
  return message?.createdAt ?? 0;
}

export function toLastMessage(message: ChatMessage): LastMessage {
  return {
    senderId: message.senderId,
    content: message.content,
    createdAt: message.createdAt,
    deleted: message.deleted,
    imageCount: message.images.length,
    card: message.card,
  };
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
  const count = chat.unread || 0;
  if (count <= 0) return 0;
  const latest = chat.lastMessage;
  if (!latest || latest.deleted) return 0;
  if (me && latest.senderId?.toLowerCase() === me.toLowerCase()) return 0;
  const seen = readUpTo[chat.id];
  if (seen !== undefined && messageTime(latest) <= seen) return 0;
  return count;
}

interface ChatState {
  chats: ComputedChat[];
  error: string | null;
  readUpTo: ReadUpTo;

  loadChats: () => Promise<void>;
  showStored: (chats: ComputedChat[]) => void;
  markChatRead: (chatId: string, upTo: number) => void;
  setLatestMessage: (chatId: string, message: ChatMessage) => void;
}

export const useChatStore = create<ChatState>((set, get) => ({
  chats: [],
  error: null,
  readUpTo: loadReadUpTo(),

  loadChats: async () => {
    const setCurrent = accountScope.untilNext(set);
    try {
      const chats = await getPrivateChats();
      setCurrent({ chats });
    } catch (e) {
      setCurrent({ error: String(e) });
    }
  },

  showStored: (chats) => {
    if (get().chats.length === 0) set({ chats });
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
        c.id === chatId && messageTime(message) >= messageTime(c.lastMessage)
          ? { ...c, lastMessage: toLastMessage(message) }
          : c,
      ),
    }));
  },
}));

forgetOnSwitch(useChatStore, ['readUpTo']);

window.addEventListener('storage', (event) => {
  if (event.key === READ_KEY) useChatStore.setState({ readUpTo: loadReadUpTo() });
});

export const findPrivateChat = (chats: ComputedChat[], friendUuid: string) => {
  const friend = friendUuid.toLowerCase();
  return chats.find(
    (chat) => chat.members.length === 2 && chat.members.some((member) => member.toLowerCase() === friend),
  );
};
