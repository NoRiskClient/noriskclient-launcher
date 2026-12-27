import { useLayoutEffect } from "react";
import { useModSearchStore } from "../../../store/useModSearchStore";
import { useThemeStore } from "../../../store/useThemeStore";

/**
 * Snapshot/restore wrapper for the global `useModSearchStore`.
 *
 * Why: `ModrinthSearchV2` auto-applies the selected profile's `game_version`
 * / `loader` to the global search store (see `ModrinthSearchV2.tsx:1410`).
 * That's fine while the user is inside the profile's add-content flow, but
 * it leaks into the standalone `/mods` tab — open a 1.7 Forge profile's
 * add-mods sheet, close it, navigate to /mods, and you're still filtered to
 * 1.7 + Forge. The store even persists to `sessionStorage` so the leak
 * survives reloads.
 *
 * While `active` is true we hold a snapshot of the whole store, taken before
 * the search inside the sheet can write to it, and restore it when `active`
 * flips false (or the hook unmounts). Results of the other mod source are
 * dropped so that the standalone tab searches again.
 */

const NO_RESULTS = { searchResults: [], totalHits: 0, offset: 0, scrollPosition: 0 };

export function useModSearchStoreSnapshot(active: boolean) {
  useLayoutEffect(() => {
    if (!active) return;
    const snapshot = useModSearchStore.getState();
    const { modSource } = useThemeStore.getState();
    return () => {
      const isSameSource = useThemeStore.getState().modSource === modSource;
      useModSearchStore.setState(isSameSource ? snapshot : { ...snapshot, ...NO_RESULTS });
    };
  }, [active]);
}
