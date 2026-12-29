import { create } from "zustand";
import { equipVanillaCape, findEquipped, getOwnedVanillaCapes, retryOwnedVanillaCapes } from "../services/vanilla-cape-service";
import { invalidateVanillaCape } from "../services/cosmetic-cache";
import type { VanillaCape } from "../types/vanillaCapes";
import { accountScope, forgetOnSwitch } from "../lib/account-scope";

interface VanillaCapeState {
  ownedCapes: VanillaCape[];
  equippedCape: VanillaCape | null;
  isLoading: boolean;
  loadFailed: boolean;

  fetchOwnedCapes: (accountId: string, retry?: boolean) => Promise<void>;
  equipCape: (capeId: string | null) => Promise<void>;
  setLoading: (loading: boolean) => void;
}

export const useVanillaCapeStore = create<VanillaCapeState>()((set, get) => ({
  ownedCapes: [],
  equippedCape: null,
  isLoading: false,
  loadFailed: false,

  fetchOwnedCapes: async (accountId: string, retry = false) => {
    if (get().isLoading) {
      console.log("Skipping fetch - already loading");
      return;
    }

    const setCurrent = accountScope.untilNext(set);
    set({ isLoading: true });
    try {
      const ownedCapes = await (retry ? retryOwnedVanillaCapes : getOwnedVanillaCapes)(accountId);
      
      setCurrent({ 
        ownedCapes, 
        equippedCape: findEquipped(ownedCapes),
        isLoading: false,
        loadFailed: false,
      });
    } catch (error) {
      setCurrent({ isLoading: false, loadFailed: true });
      console.error("Failed to fetch owned vanilla capes:", error);
    }
  },

  equipCape: async (capeId: string | null) => {
    const previousEquipped = get().equippedCape;
    
    try {
      if (capeId === null) {
        set({ equippedCape: null });
      } else {
        const cape = get().ownedCapes.find(c => c.id === capeId);
        if (cape) {
          set({ equippedCape: { ...cape, equipped: true } });
        }
      }

      await equipVanillaCape(capeId);
      invalidateVanillaCape();

      set(state => ({
        ownedCapes: state.ownedCapes.map(cape => ({
          ...cape,
          equipped: cape.id === capeId
        }))
      }));
    } catch (error) {
      set({ equippedCape: previousEquipped });
      console.error("Failed to equip vanilla cape:", error);
      throw error; // Re-throw so the calling code can handle the error
    }
  },

  setLoading: (loading: boolean) => {
    set({ isLoading: loading });
  },
}));

forgetOnSwitch(useVanillaCapeStore);
