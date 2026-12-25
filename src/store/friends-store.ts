import { create } from 'zustand';
import { invoke } from '@tauri-apps/api/core';
import { translateApiError } from '../utils/nrc-error-translations';
import { withPresence, type PresenceChange } from '../lib/friend-presence';
import { sameUuid } from '../lib/uuid';
import { isConnectionProblem, whenSlow } from '../lib/connection';
import { useChatStore, type ComputedChat } from './chat-store';

export type OnlineState = 'ONLINE' | 'OFFLINE' | 'AFK' | 'BUSY' | 'INVISIBLE';

export interface FriendsFriendUser {
  uuid: string;
  username: string;
  state: OnlineState;
  gameState: OnlineState;
  clients: string[];
  server: string | null;
  pingEnabled: boolean | null;
  lastSeenAt?: number | null;
  rank?: string | null;
  noriskPlus?: boolean;
  loginStreak?: LoginStreak | null;
}

export interface LoginStreak {
  days: number;
  maxDays: number;
  lastDay?: string | null;
}

export interface FriendsUser {
  uuid: string;
  username: string;
  state: OnlineState;
  server: string | null;
  privacy: {
    showServer: boolean;
    allowRequests: boolean;
    allowServerInvites: boolean;
  };
}

export interface FriendRequestUser {
  uuid: string;
  username: string;
}

export type FriendsView = "chat" | "requests" | null;

export interface FriendRequestWithUsers {
  id: string;
  sender: string;
  receiver: string;
  state: 'PENDING' | 'ACCEPTED' | 'DENIED' | 'WITHDRAWN' | 'NONE';
  timestamp: number;
  users: FriendRequestUser[];
}

type LoadedFriend = Omit<FriendsFriendUser, 'gameState'>;

interface StoredFriends {
  account: string;
  user: FriendsUser | null;
  friends: LoadedFriend[];
  chats: ComputedChat[];
}

const SLOW_MS = 5_000;
const toFriend = (friend: LoadedFriend) => withPresence(friend, { gameState: friend.state });

const involves = (request: FriendRequestWithUsers, uuid: string) => request.users.some((u) => u.uuid === uuid);
const requestsOf = (requests: FriendRequestWithUsers[], uuid: string) => requests.filter((r) => involves(r, uuid));
const withoutRequestsOf = (requests: FriendRequestWithUsers[], uuid: string) =>
  requests.filter((r) => !involves(r, uuid));

const NO_ACCOUNT = {
  friends: [],
  pendingRequests: [],
  currentUser: null,
  hasLoadedFriends: false,
  activeView: null,
  activeChatFriend: null,
  lastFetchedAt: null,
} satisfies Partial<FriendsState>;

interface FriendsState {
  friends: FriendsFriendUser[];
  pendingRequests: FriendRequestWithUsers[];
  currentUser: FriendsUser | null;
  currentUserError: string | null;
  isLoading: boolean;
  hasLoadedFriends: boolean;
  activeView: FriendsView;
  liveConnected: boolean;
  offline: boolean;
  error: string | null;
  activeChatFriend: FriendsFriendUser | null;
  lastFetchedAt: number | null;

  showStored: () => Promise<void>;
  loadFriends: (force?: boolean) => Promise<void>;
  loadPendingRequests: () => Promise<void>;
  loadCurrentUser: () => Promise<void>;

  sendRequest: (name: string) => Promise<void>;
  acceptRequest: (uuid: string) => Promise<void>;
  denyRequest: (uuid: string) => Promise<void>;
  removeFriend: (uuid: string) => Promise<void>;

  setStatus: (state: OnlineState) => Promise<void>;
  togglePing: (uuid: string) => Promise<boolean>;


  updatePresence: (uuid: string, change: PresenceChange) => void;
  addFriend: (friend: FriendsFriendUser) => void;
  removeFriendFromList: (uuid: string) => void;
  removeFriendByUuid: (uuid: string) => void;
  setLiveConnected: (connected: boolean) => void;
  addPendingRequest: (request: FriendRequestWithUsers) => void;
  removePendingRequest: (id: string) => void;
  openChat: (friend: FriendsFriendUser) => void;
  openView: (view: Exclude<FriendsView, "chat">) => void;
  updatePrivacySetting: (setting: string, value: boolean) => Promise<void>;
}

function leaveOtherAccount(account: string) {
  const { currentUser } = useFriendsStore.getState();
  if (!currentUser || sameUuid(currentUser.uuid, account)) return;
  useFriendsStore.setState(NO_ACCOUNT);
  useChatStore.getState().showStored([], true);
}

export const useFriendsStore = create<FriendsState>((set, get) => ({
  friends: [],
  pendingRequests: [],
  currentUser: null,
  currentUserError: null,
  isLoading: false,
  hasLoadedFriends: false,
  activeView: null,
  liveConnected: false,
  offline: false,
  error: null,
  activeChatFriend: null,
  lastFetchedAt: null,

  showStored: async () => {
    const stored = await invoke<StoredFriends | null>('get_stored_friends').catch(() => null);
    if (!stored) return;
    leaveOtherAccount(stored.account);
    if (!stored.user) return;
    const { currentUser, friends, hasLoadedFriends } = get();
    const isShown = sameUuid(currentUser?.uuid, stored.account);
    if (isShown && (hasLoadedFriends || friends.length > 0)) return;
    set({ currentUser: stored.user, friends: stored.friends.map(toFriend) });
    useChatStore.getState().showStored(stored.chats, !isShown);
  },

  loadFriends: async (force = false) => {
    const state = get();
    const now = Date.now();
    const staleTime = 30_000; // 30 seconds

    // Skip if we have data and it's not stale (unless forced)
    if (!force && state.friends.length > 0 && state.lastFetchedAt && (now - state.lastFetchedAt) < staleTime) {
      return;
    }

    set({ isLoading: !state.hasLoadedFriends && state.friends.length === 0, error: null });
    try {
      const loaded = await whenSlow(invoke<LoadedFriend[]>('get_friends'), SLOW_MS, () => set({ offline: true }));
      const friends = loaded.map(toFriend);
      set((s) => ({
        friends,
        offline: false,
        isLoading: false,
        hasLoadedFriends: true,
        lastFetchedAt: now,
        activeChatFriend: s.activeChatFriend
          ? friends.find((f) => f.uuid === s.activeChatFriend?.uuid) ?? s.activeChatFriend
          : null,
      }));
    } catch (e) {
      set({ error: translateApiError(e), isLoading: false, offline: isConnectionProblem(e) });
    }
  },

  loadPendingRequests: async () => {
    try {
      const pendingRequests = await invoke<FriendRequestWithUsers[]>('get_pending_requests');
      set({ pendingRequests });
    } catch (e) {
      set({ error: translateApiError(e) });
    }
  },

  loadCurrentUser: async () => {
    try {
      const currentUser = await whenSlow(invoke<FriendsUser>('get_friends_user'), SLOW_MS, () => set({ offline: true }));
      leaveOtherAccount(currentUser.uuid);
      set({ currentUser, currentUserError: null });
    } catch (e) {
      const message = translateApiError(e);
      set({ error: message, currentUserError: message, offline: isConnectionProblem(e) });
    }
  },

  sendRequest: async (name: string) => {
    try {
      await invoke('send_friend_request', { targetName: name });
    } catch (e) {
      set({ error: translateApiError(e) });
      throw e;
    }
  },

  acceptRequest: async (uuid: string) => {
    const removed = requestsOf(get().pendingRequests, uuid);
    const user = removed.flatMap((r) => r.users).find((u) => u.uuid === uuid);
    const alreadyFriend = get().friends.some((f) => f.uuid === uuid);
    set((state) => ({
      pendingRequests: withoutRequestsOf(state.pendingRequests, uuid),
      friends:
        user && !alreadyFriend
          ? [...state.friends, { uuid, username: user.username, state: 'OFFLINE', gameState: 'OFFLINE', clients: [], server: null, pingEnabled: true }]
          : state.friends,
    }));
    try {
      await invoke('accept_friend_request', { targetUuid: uuid });
    } catch (e) {
      set((state) => ({
        pendingRequests: [...state.pendingRequests, ...removed],
        friends: alreadyFriend ? state.friends : state.friends.filter((f) => f.uuid !== uuid),
        error: translateApiError(e),
      }));
      throw e;
    }
  },

  denyRequest: async (uuid: string) => {
    const removed = requestsOf(get().pendingRequests, uuid);
    set((state) => ({ pendingRequests: withoutRequestsOf(state.pendingRequests, uuid) }));
    try {
      await invoke('deny_friend_request', { targetUuid: uuid });
    } catch (e) {
      set((state) => ({ pendingRequests: [...state.pendingRequests, ...removed], error: translateApiError(e) }));
      throw e;
    }
  },

  removeFriend: async (uuid: string) => {
    const removed = get().friends.find((f) => f.uuid === uuid);
    set((state) => ({
      friends: state.friends.filter((f) => f.uuid !== uuid),
      ...(state.activeChatFriend?.uuid === uuid ? { activeChatFriend: null, activeView: null } : {}),
    }));
    try {
      await invoke('remove_friend', { targetUuid: uuid });
    } catch (e) {
      set((state) => ({
        friends: removed && !state.friends.some((f) => f.uuid === uuid) ? [...state.friends, removed] : state.friends,
        error: translateApiError(e),
      }));
      throw e;
    }
  },

  setStatus: async (status: OnlineState) => {
    try {
      const newStatus = await invoke<OnlineState>('set_online_status', { status });
      set((state) => ({
        currentUser: state.currentUser
          ? { ...state.currentUser, state: newStatus }
          : null,
      }));
    } catch (e) {
      set({ error: translateApiError(e) });
      throw e;
    }
  },

  togglePing: async (uuid: string) => {
    try {
      const enabled = await invoke<boolean>('toggle_friend_ping', { friendUuid: uuid });
      set((state) => ({
        friends: state.friends.map((f) =>
          f.uuid === uuid ? { ...f, pingEnabled: enabled } : f
        ),
        activeChatFriend:
          state.activeChatFriend?.uuid === uuid
            ? { ...state.activeChatFriend, pingEnabled: enabled }
            : state.activeChatFriend,
      }));
      return enabled;
    } catch (e) {
      set({ error: translateApiError(e) });
      throw e;
    }
  },

  updatePresence: (uuid: string, change: PresenceChange) => {
    const update = (friend: FriendsFriendUser) => (sameUuid(friend.uuid, uuid) ? withPresence(friend, change) : friend);
    set((s) => ({
      friends: s.friends.map(update),
      activeChatFriend: s.activeChatFriend && update(s.activeChatFriend),
    }));
  },

  addFriend: (friend: FriendsFriendUser) => {
    set((s) => ({
      friends: [...s.friends.filter((f) => f.uuid !== friend.uuid), friend],
    }));
  },

  removeFriendFromList: (uuid: string) => {
    set((s) => ({
      friends: s.friends.filter((f) => f.uuid !== uuid),
    }));
  },

  removeFriendByUuid: (uuid: string) => {
    set((s) => ({
      friends: s.friends.filter((f) => f.uuid !== uuid),
    }));
  },

  setLiveConnected: (connected: boolean) => {
    set({ liveConnected: connected });
  },

  addPendingRequest: (request: FriendRequestWithUsers) => {
    set((s) => ({
      pendingRequests: [...s.pendingRequests, request],
    }));
  },

  removePendingRequest: (id: string) => {
    set((s) => ({
      pendingRequests: s.pendingRequests.filter((r) => r.id !== id),
    }));
  },

  openChat: (friend: FriendsFriendUser) => set({ activeChatFriend: friend, activeView: "chat" }),
  openView: (view) => set({ activeView: view, activeChatFriend: null }),
  updatePrivacySetting: async (setting: string, value: boolean) => {
    try {
      await invoke('update_privacy_setting', { setting, value });
      set((state) => ({
        currentUser: state.currentUser
          ? {
              ...state.currentUser,
              privacy: {
                ...state.currentUser.privacy,
                [setting === 'showServer' ? 'showServer' : setting === 'allowRequests' ? 'allowRequests' : 'allowServerInvites']: value,
              },
            }
          : null,
      }));
    } catch (e) {
      set({ error: translateApiError(e) });
      throw e;
    }
  },
}));
