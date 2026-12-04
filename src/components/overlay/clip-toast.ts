import type { TFunction } from "i18next";

import { errorKey } from "../../services/clip-service";

export interface SavedClip {
  duration_seconds: number;
  size_bytes: number;
}

export interface ClipFailure {
  code: string;
}

export function savedText(t: TFunction, clip: SavedClip): [string, string] {
  return [
    t("overlay.clip.saved"),
    t("overlay.clip.details", {
      seconds: Math.round(clip.duration_seconds),
      megabytes: Math.round(clip.size_bytes / 1_000_000),
    }),
  ];
}

export function failedText(t: TFunction, error: ClipFailure): [string, string] {
  return [
    t(`overlay.clip.error.${errorKey(error.code)}`, {
      defaultValue: t("overlay.clip.error.generic"),
    }),
    t(`overlay.clip.error.${errorKey(error.code)}.hint`, { defaultValue: "" }),
  ];
}

export function playChime(failed = false) {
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
