import { create } from "zustand";

interface McRealOverlayState {
  open: boolean;
  show: () => void;
  hide: () => void;
}

export const useMcRealOverlayStore = create<McRealOverlayState>((set) => ({
  open: false,
  show: () => set({ open: true }),
  hide: () => set({ open: false }),
}));
