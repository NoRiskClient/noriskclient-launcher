import { useEffect, useState } from "react";

import { getProfileOptionsUsage } from "../services/game-options-service";
import type { GameOptionsUsage } from "../types/gameOptions";
import { parseErrorMessage } from "../utils/error-utils";
import { logError } from "../utils/logging-utils";

const REFRESH_INTERVAL_MS = 2000;
const NOT_USED: GameOptionsUsage = { inUse: false, sharedWith: [] };

export function useGameOptionsUsage(profileId: string): GameOptionsUsage | null {
  const [usage, setUsage] = useState<GameOptionsUsage | null>(null);

  useEffect(() => {
    let stopped = false;
    let failed = false;
    let timer: ReturnType<typeof setTimeout> | undefined;

    const refresh = async () => {
      try {
        const next = await getProfileOptionsUsage(profileId);
        if (stopped) return;
        failed = false;
        setUsage((current) => (JSON.stringify(current) === JSON.stringify(next) ? current : next));
      } catch (error) {
        if (stopped) return;
        if (!failed) logError(`Failed to check who uses the options of profile ${profileId}: ${parseErrorMessage(error)}`);
        failed = true;
        setUsage((current) => current ?? NOT_USED);
      }
      timer = setTimeout(refresh, REFRESH_INTERVAL_MS);
    };

    setUsage(null);
    void refresh();
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, [profileId]);

  return usage;
}
