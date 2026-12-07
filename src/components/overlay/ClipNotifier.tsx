import { useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useTranslation } from "react-i18next";

import { isLinux } from "../../utils/platform";
import { logError } from "../../utils/logging-utils";
import { useThemeStore } from "../../store/useThemeStore";
import { failedText, playChime, savedText, type ClipFailure, type SavedClip } from "./clip-toast";

interface ClipError extends ClipFailure {
  destination?: string;
}

async function presentation(): Promise<string> {
  return invoke<string>("capture_overlay_presentation").catch(() => "window");
}

export function ClipNotifier() {
  const { t } = useTranslation();

  useEffect(() => {
    if (!isLinux()) return;
    const send = async ([summary, body]: [string, string], failed: boolean) => {
      const mode = await presentation();
      if (mode === "native") {
        const accent = useThemeStore.getState().accentColor.value;
        invoke("capture_native_toast", { summary, body, failed, accent }).catch((error) =>
          logError(`[ClipNotifier] Could not show the clip toast: ${error}`),
        );
      } else if (mode === "notification") {
        invoke("capture_notify", { summary, body }).catch((error) =>
          logError(`[ClipNotifier] Could not send the clip notification: ${error}`),
        );
      } else {
        return;
      }
      playChime(failed);
    };
    const saved = listen<SavedClip>("clip_saved", (event) => {
      void send(savedText(t, event.payload), false);
    });
    const failed = listen<ClipError>("clip_error", (event) => {
      if (event.payload.code === "audio_device" || event.payload.destination) return;
      void send(failedText(t, event.payload), true);
    });
    return () => {
      saved.then((stop) => stop()).catch(() => {});
      failed.then((stop) => stop()).catch(() => {});
    };
  }, [t]);

  return null;
}
