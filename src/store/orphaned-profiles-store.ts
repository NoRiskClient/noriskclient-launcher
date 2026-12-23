import { create } from "zustand";
import { parseIgnoredFolders, type OrphanedProfile } from "../lib/orphaned-profiles";
import { listOrphanedProfiles } from "../services/profile-service";
import { readStored, writeStored } from "../utils/local-storage";
import { logError } from "../utils/logging-utils";

const IGNORED_KEY = "nrc.orphanedProfiles.ignored";

const readIgnored = () => readStored(IGNORED_KEY, parseIgnoredFolders, []);

interface OrphanedProfilesState {
  orphans: OrphanedProfile[];
  searched: boolean;
  load: () => Promise<void>;
  hide: () => void;
  ignore: () => void;
  remove: (folder: string) => void;
}

export const useOrphanedProfilesStore = create<OrphanedProfilesState>((set, get) => ({
  orphans: [],
  searched: false,
  load: async () => {
    if (get().searched) return;
    try {
      const ignored = readIgnored();
      const found = await listOrphanedProfiles();
      set({ orphans: found.filter((orphan) => !ignored.includes(orphan.folder)), searched: true });
    } catch (err) {
      logError(`Failed to look for unknown profile folders: ${err}`);
    }
  },
  hide: () => set({ orphans: [] }),
  ignore: () => {
    const folders = get().orphans.map((orphan) => orphan.folder);
    writeStored(IGNORED_KEY, JSON.stringify([...readIgnored(), ...folders]));
    set({ orphans: [] });
  },
  remove: (folder) => set({ orphans: get().orphans.filter((orphan) => orphan.folder !== folder) }),
}));
