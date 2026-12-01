import { create } from "zustand";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getLauncherConfig, LAUNCHER_CONFIG_SAVED } from "../services/launcher-config-service";
import { isStreamerModeActive, type StreamerModeSetting } from "../lib/streamer-mode";
import type { LauncherConfig } from "../types/launcherConfig";
import { log } from "../utils/logging-utils";

interface StreamerModeState {
  setting: StreamerModeSetting | null;
  detected: boolean | null;
}

export const useStreamerModeStore = create<StreamerModeState>(() => ({
  setting: null,
  detected: null,
}));

export const useStreamerMode = () =>
  useStreamerModeStore((state) => isStreamerModeActive(state.setting, state.detected));

const applyConfig = (config: LauncherConfig) => useStreamerModeStore.setState({ setting: config.streamer_mode ?? "auto" });

window.addEventListener(LAUNCHER_CONFIG_SAVED, (event) => applyConfig((event as CustomEvent<LauncherConfig>).detail));

listen<boolean>("streaming-detected", (event) => {
  useStreamerModeStore.setState({ detected: event.payload });
}).catch((error) => log("error", `[StreamerMode] Failed to listen for streaming detection: ${error}`));

invoke<boolean | null>("is_streaming_detected")
  .then((detected) => {
    if (detected !== null) useStreamerModeStore.setState({ detected });
  })
  .catch((error) => log("error", `[StreamerMode] Failed to read streaming detection: ${error}`));

getLauncherConfig()
  .then(applyConfig)
  .catch((error) => log("error", `[StreamerMode] Failed to read streamer mode setting: ${error}`));
