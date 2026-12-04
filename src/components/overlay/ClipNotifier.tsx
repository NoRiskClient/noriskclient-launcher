import { useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useTranslation } from "react-i18next";

import { isLinux } from "../../utils/platform";
import { failedText, playChime, savedText, type ClipFailure, type SavedClip } from "./clip-toast";

interface ClipError extends ClipFailure {
  destination?: string;
}

async function notifies(): Promise<boolean> {
  return invoke<string>("capture_overlay_presentation")
    .then((presentation) => presentation === "notification")
    .catch(() => false);
}

export function ClipNotifier() {
  const { t } = useTranslation();

  useEffect(() => {
    if (!isLinux()) return;
    const send = async ([summary, body]: [string, string], failed: boolean) => {
      if (!(await notifies())) return;
      invoke("capture_notify", { summary, body }).catch(() => {});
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
