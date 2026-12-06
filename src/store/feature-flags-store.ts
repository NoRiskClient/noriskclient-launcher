import { create } from "zustand";
import { persist } from "zustand/middleware";
import { logError } from "../utils/logging-utils";
import { type FeatureFlags, getFeatureFlags, onFeatureFlagsUpdated } from "../services/feature-flags-service";

interface FeatureFlagsState {
  flags: FeatureFlags;
}

export const useFeatureFlagsStore = create<FeatureFlagsState>()(
  persist(() => ({ flags: { flags: {} } }), { name: "norisk-feature-flags" }),
);

const remember = (flags: FeatureFlags) => useFeatureFlagsStore.setState({ flags });

getFeatureFlags()
  .then(remember)
  .catch((err) => logError(`[FeatureFlags] Keeping the last known flags: ${err}`));
void onFeatureFlagsUpdated(remember);
