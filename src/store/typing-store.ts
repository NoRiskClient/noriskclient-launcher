import { create } from "zustand";
import { applyTyping, type TypingEvent, type TypingFriends } from "../lib/typing";

interface TypingState {
  friends: TypingFriends;
  apply: (event: TypingEvent) => void;
  clear: () => void;
}

export const useTypingStore = create<TypingState>((set) => ({
  friends: {},
  apply: (event) => set((s) => ({ friends: applyTyping(s.friends, event) })),
  clear: () => set({ friends: {} }),
}));
