import { useCallback, useEffect, useRef, useState } from "react";
import { Icon } from "@iconify/react";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";

import { useThemeStore } from "../../store/useThemeStore";
import { errorKey } from "../../services/clip-service";

const HOLD_MS = 2600;
const FADE_MS = 400;

interface ClipManifest {
  path: string;
  duration_seconds: number;
  size_bytes: number;
  width: number;
  height: number;
}

interface CaptureError {
  code: string;
  message: string;
  recoverable: boolean;
  destination?: string;
}

type Shown =
  | { kind: "saved"; clip: ClipManifest }
  | { kind: "error"; error: CaptureError };

export function ClipOverlay() {
  const { t } = useTranslation();
  const [shown, setShown] = useState<Shown | null>(null);
  const [leaving, setLeaving] = useState(false);
  const timers = useRef<number[]>([]);
  const notifying = useRef<Promise<boolean> | null>(null);

  const clearTimers = useCallback(() => {
    for (const id of timers.current) window.clearTimeout(id);
    timers.current = [];
  }, []);

  const notifyInstead = useCallback(
    async (next: Shown) => {
      notifying.current ??= invoke<string>("capture_overlay_presentation")
        .then((presentation) => presentation === "notification")
        .catch(() => false);
      if (!(await notifying.current)) return false;
      const [summary, body] =
        next.kind === "saved"
          ? [
              t("overlay.clip.saved"),
              t("overlay.clip.details", {
                seconds: Math.round(next.clip.duration_seconds),
                megabytes: Math.round(next.clip.size_bytes / 1_000_000),
              }),
            ]
          : [
              t(`overlay.clip.error.${errorKey(next.error.code)}`, {
                defaultValue: t("overlay.clip.error.generic"),
              }),
              t(`overlay.clip.error.${errorKey(next.error.code)}.hint`, { defaultValue: "" }),
            ];
      invoke("capture_notify", { summary, body }).catch(() => {});
      return true;
    },
    [t],
  );

  const present = useCallback(
    async (next: Shown) => {
      if (await notifyInstead(next)) return;
      clearTimers();
      setShown(next);
      setLeaving(false);

      let revealed = false;
      const reveal = () => {
        if (revealed) return;
        revealed = true;
        invoke("capture_show_overlay")
          .catch(() => {})
          .finally(() => playChime(next.kind === "error"));
      };
      requestAnimationFrame(reveal);
      timers.current.push(window.setTimeout(reveal, 60));

      timers.current.push(
        window.setTimeout(() => setLeaving(true), HOLD_MS),
        window.setTimeout(() => {
          invoke("capture_hide_overlay").catch(() => {});
          setShown(null);
        }, HOLD_MS + FADE_MS),
      );
    },
    [clearTimers, notifyInstead],
  );

  useEffect(() => {
    const saved = listen<ClipManifest>("clip_saved", (event) => {
      present({ kind: "saved", clip: event.payload });
    });

    const failed = listen<CaptureError>("clip_error", (event) => {
      if (event.payload.code === "audio_device" || event.payload.destination) return;
      present({ kind: "error", error: event.payload });
    });

    return () => {
      clearTimers();
      saved.then((stop) => stop()).catch(() => {});
      failed.then((stop) => stop()).catch(() => {});
    };
  }, [clearTimers, present]);

  if (!shown) return null;

  if (shown.kind === "error") {
    return (
      <OverlayPanel leaving={leaving} tone="warning">
        <Icon
          icon="solar:danger-triangle-bold"
          className="h-6 w-6 shrink-0 text-yellow-400"
        />
        <div className="min-w-0 flex-1">
          <p className="truncate font-smallcaps text-base tracking-wider text-white text-shadow-sm">
            {t(`overlay.clip.error.${errorKey(shown.error.code)}`, {
              defaultValue: t("overlay.clip.error.generic"),
            })}
          </p>
          <p className="mt-0.5 truncate font-minecraft text-xs text-white/60">
            {t(`overlay.clip.error.${errorKey(shown.error.code)}.hint`, { defaultValue: "" })}
          </p>
        </div>
      </OverlayPanel>
    );
  }

  const clip = shown.clip;

  const seconds = Math.round(clip.duration_seconds);
  const megabytes = Math.round(clip.size_bytes / 1_000_000);

  return (
    <OverlayPanel leaving={leaving} tone="accent">
      <AccentIcon icon="solar:videocamera-record-bold" />

      <div className="min-w-0 flex-1">
        <p className="truncate font-smallcaps text-base tracking-wider text-white text-shadow-sm">
          {t("overlay.clip.saved")}
        </p>
        <p className="mt-0.5 truncate font-minecraft text-xs text-white/60">
          {t("overlay.clip.details", { seconds, megabytes })}
        </p>
      </div>
    </OverlayPanel>
  );
}

function AccentIcon({ icon }: { icon: string }) {
  const accentColor = useThemeStore((state) => state.accentColor);
  return <Icon icon={icon} className="h-6 w-6 shrink-0" style={{ color: accentColor.value }} />;
}

function OverlayPanel({
  leaving,
  tone,
  children,
}: {
  leaving: boolean;
  tone: "accent" | "warning";
  children: React.ReactNode;
}) {
  const accentColor = useThemeStore((state) => state.accentColor);
  const edge = tone === "accent" ? accentColor.value : "#facc15";

  return (
    <div
      className="flex h-screen w-screen items-center justify-center"
      style={{
        opacity: leaving ? 0 : 1,
        transform: leaving ? "translateY(8px)" : "translateY(0)",
        transition: `opacity ${FADE_MS}ms ease, transform ${FADE_MS}ms ease`,
      }}
    >
      <div
        className="flex h-full w-full items-center gap-3 rounded-lg border bg-black/85 px-4 backdrop-blur-md"
        style={{
          borderColor: `${edge}80`,
          borderBottomWidth: 2,
          borderBottomColor: edge,
          backgroundImage: `linear-gradient(${edge}20, ${edge}20)`,
        }}
      >
        {children}
      </div>
    </div>
  );
}

function playChime(failed = false) {
  try {
    const AudioContextClass =
      window.AudioContext ??
      (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
    if (!AudioContextClass) return;

    const context = new AudioContextClass();
    context.resume().catch(() => {});
    const now = context.currentTime;

    const notes = failed
      ? ([
          [740, 0],
          [554, 0.09],
        ] as const)
      : ([
          [880, 0],
          [1318.5, 0.09],
        ] as const);

    for (const [frequency, start] of notes) {
      const oscillator = context.createOscillator();
      const gain = context.createGain();

      oscillator.type = "sine";
      oscillator.frequency.value = frequency;

      gain.gain.setValueAtTime(0, now + start);
      gain.gain.linearRampToValueAtTime(0.16, now + start + 0.015);
      gain.gain.exponentialRampToValueAtTime(0.0001, now + start + 0.22);

      oscillator.connect(gain).connect(context.destination);
      oscillator.start(now + start);
      oscillator.stop(now + start + 0.24);
    }

    window.setTimeout(() => context.close().catch(() => {}), 800);
  } catch {}
}
