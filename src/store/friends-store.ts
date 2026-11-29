import { create } from 'zustand';
import { invoke } from '@tauri-apps/api/core';
import { translateApiError } from '../utils/nrc-error-translations';

export type OnlineState = 'ONLINE' | 'OFFLINE' | 'AFK' | 'BUSY' | 'INVISIBLE';

export interface FriendsFriendUser {
  uuid: string;
  username: string;
  state: OnlineState;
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

const involves = (request: FriendRequestWithUsers, uuid: string) => request.users.some((u) => u.uuid === uuid);
const requestsOf = (requests: FriendRequestWithUsers[], uuid: string) => requests.filter((r) => involves(r, uuid));
const withoutRequestsOf = (requests: FriendRequestWithUsers[], uuid: string) =>
  requests.filter((r) => !involves(r, uuid));

interface FriendsState {
  friends: FriendsFriendUser[];
  pendingRequests: FriendRequestWithUsers[];
  currentUser: FriendsUser | null;
  isLoading: boolean;
  hasLoadedFriends: boolean;
  activeView: FriendsView;
  wsConnected: boolean;
  error: string | null;
  activeChatFriend: FriendsFriendUser | null;
  lastFetchedAt: number | null;

  loadFriends: (force?: boolean) => Promise<void>;
  loadPendingRequests: () => Promise<void>;
  loadCurrentUser: () => Promise<void>;

  sendRequest: (name: string) => Promise<void>;
  acceptRequest: (uuid: string) => Promise<void>;
  denyRequest: (uuid: string) => Promise<void>;
  removeFriend: (uuid: string) => Promise<void>;

  setStatus: (state: OnlineState) => Promise<void>;
  togglePing: (uuid: string) => Promise<boolean>;

  connectWebSocket: () => Promise<void>;
  disconnectWebSocket: () => Promise<void>;

  updateFriendStatus: (uuid: string, state: OnlineState) => void;
  updateFriendServer: (uuid: string, server: string | null) => void;
  updateFriendState: (uuid: string, state: OnlineState, server?: string) => void;
  addFriend: (friend: FriendsFriendUser) => void;
  removeFriendFromList: (uuid: string) => void;
  removeFriendByUuid: (uuid: string) => void;
  setWsConnected: (connected: boolean) => void;
  addPendingRequest: (request: FriendRequestWithUsers) => void;
  removePendingRequest: (id: string) => void;
  openChat: (friend: FriendsFriendUser) => void;
  openView: (view: Exclude<FriendsView, "chat">) => void;
  updatePrivacySetting: (setting: string, value: boolean) => Promise<void>;
}

export const useFriendsStore = create<FriendsState>((set, get) => ({
  friends: [],
  pendingRequests: [],
  currentUser: null,
  isLoading: false,
  hasLoadedFriends: false,
  activeView: null,
  wsConnected: false,
  error: null,
  activeChatFriend: null,
  lastFetchedAt: null,

  loadFriends: async (force = false) => {
    const state = get();
    const now = Date.now();
    const staleTime = 30_000; // 30 seconds

    // Skip if we have data and it's not stale (unless forced)
    if (!force && state.friends.length > 0 && state.lastFetchedAt && (now - state.lastFetchedAt) < staleTime) {
      return;
    }

    set({ isLoading: !state.hasLoadedFriends, error: null });
    try {
      const friends = await invoke<FriendsFriendUser[]>('get_friends');
      set((s) => ({
        friends,
        isLoading: false,
        hasLoadedFriends: true,
        lastFetchedAt: now,
        activeChatFriend: s.activeChatFriend
          ? friends.find((f) => f.uuid === s.activeChatFriend?.uuid) ?? s.activeChatFriend
          : null,
      }));
    } catch (e) {
      set({ error: String(e), isLoading: false });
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
      const currentUser = await invoke<FriendsUser>('get_friends_user');
      set({ currentUser });
    } catch (e) {
      set({ error: translateApiError(e) });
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
          ? [...state.friends, { uuid, username: user.username, state: 'OFFLINE', server: null, pingEnabled: true }]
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

  connectWebSocket: async () => {
    try {
      await invoke('connect_friends_websocket');
    } catch (e) {
      set({ error: translateApiError(e) });
    }
  },

  disconnectWebSocket: async () => {
    try {
      await invoke('disconnect_friends_websocket');
      set({ wsConnected: false });
    } catch (e) {
      set({ error: translateApiError(e) });
    }
  },

  updateFriendStatus: (uuid: string, state: OnlineState) => {
    set((s) => ({
      friends: s.friends.map((f) =>
        f.uuid === uuid ? { ...f, state } : f
      ),
    }));
  },

  updateFriendServer: (uuid: string, server: string | null) => {
    set((s) => ({
      friends: s.friends.map((f) =>
        f.uuid === uuid ? { ...f, server } : f
      ),
    }));
  },

  updateFriendState: (uuid: string, state: OnlineState, server?: string) => {
    set((s) => ({
      friends: s.friends.map((f) =>
        f.uuid === uuid ? { ...f, state, server: server ?? f.server } : f
      ),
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

  setWsConnected: (connected: boolean) => {
    set({ wsConnected: connected });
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
