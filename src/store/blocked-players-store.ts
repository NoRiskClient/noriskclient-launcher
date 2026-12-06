import { create } from "zustand";
import { blockPlayer, getBlockedPlayers, unblockPlayer } from "../services/moderation-service";
import { sameUuid } from "../lib/uuid";
import type { BlockedPlayer } from "../types/report";

interface BlockedPlayersState {
  players: BlockedPlayer[];
  load: () => Promise<void>;
  block: (player: BlockedPlayer) => Promise<void>;
  unblock: (userId: string) => Promise<void>;
}

const without = (players: BlockedPlayer[], userId: string) => players.filter((p) => !sameUuid(p.userId, userId));

let pending: Promise<void> | null = null;

export const useBlockedPlayersStore = create<BlockedPlayersState>((set) => ({
  players: [],
  load: () =>
    (pending ??= getBlockedPlayers()
      .then((players) => set({ players }))
      .catch((error) => console.error("[BlockedPlayers] Failed to load:", error))
      .finally(() => {
        pending = null;
      })),
  block: async (player) => {
    await blockPlayer(player.userId);
    set((s) => ({ players: [...without(s.players, player.userId), player] }));
  },
  unblock: async (userId) => {
    await unblockPlayer(userId);
    set((s) => ({ players: without(s.players, userId) }));
  },
}));

export const useIsBlocked = (userId: string) =>
  useBlockedPlayersStore((s) => s.players.some((p) => sameUuid(p.userId, userId)));
