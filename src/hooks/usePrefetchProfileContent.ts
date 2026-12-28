import { useEffect } from "react";
import type { Profile } from "../types/profile";
import { prefetchLocalContent } from "./useLocalContentManager";

const HOVER_INTENT_MS = 150;

export function usePrefetchProfileContent(profile: Profile, active: boolean): void {
  const hasNoriskMods = profile.loader !== "vanilla" && !!profile.selected_norisk_pack_id;

  useEffect(() => {
    if (!active || profile.loader === "vanilla") return;
    const timer = setTimeout(() => {
      void prefetchLocalContent(profile.id, "Mod");
      if (hasNoriskMods) void prefetchLocalContent(profile.id, "NoRiskMod");
    }, HOVER_INTENT_MS);
    return () => clearTimeout(timer);
  }, [active, profile.id, profile.loader, hasNoriskMods]);
}
