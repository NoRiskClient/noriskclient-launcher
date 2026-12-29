import type { FriendsFriendUser, OnlineState } from "../store/friends-store";

export type PresenceChange = Partial<Pick<FriendsFriendUser, "gameState" | "clients" | "server">>;

export function shownState(gameState: OnlineState, clients: string[]): OnlineState {
  return gameState === "OFFLINE" && clients.length > 0 ? "ONLINE" : gameState;
}

export function withPresence<T extends Omit<FriendsFriendUser, "gameState" | "state">>(
  friend: T & { gameState?: OnlineState },
  change: PresenceChange,
): T & Pick<FriendsFriendUser, "gameState" | "state"> {
  const next = { ...friend, ...change };
  const gameState = next.gameState ?? "OFFLINE";
  const server = gameState === "OFFLINE" ? null : next.server;
  return { ...next, gameState, server, state: shownState(gameState, next.clients) };
}

export function chosenState(state: OnlineState): PresenceChange {
  const isHidden = state === "OFFLINE" || state === "INVISIBLE";
  return isHidden ? { gameState: state, clients: [] } : { gameState: state };
}
