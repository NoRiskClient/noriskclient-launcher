import { useEffect, useMemo, useRef, useState } from "react";
import { mediaSrc } from "../../utils/media-src";

import {
  prepareClipPreview,
  samePath,
  type AudioPreview,
  type ClipSpeed,
  type PreviewTrack,
  type Span,
  type TrackLevel,
} from "../../services/clip-service";

import type { FadeStep } from "./editor/fades";
import { timeView } from "./editor/shared";
import { rateSteps } from "./editor/speeds";

export type PreviewState = "unavailable" | "loading" | "live";

interface Options {
  path: string;
  video: React.RefObject<HTMLVideoElement | null>;
  standby: React.RefObject<HTMLVideoElement | null>;
  levels: TrackLevel[];
  muted: Record<number, Span[]>;
  swell: (seconds: number) => FadeStep[];
  speeds: ClipSpeed[];
  active: boolean;
}

export function useTrimPreview({ path, video, standby, levels, muted, swell, speeds, active }: Options): PreviewState {
  const [state, setState] = useState<PreviewState>("loading");
  const context = useRef<AudioContext | null>(null);
  const buffers = useRef<Map<number, AudioBuffer>>(new Map());
  const gains = useRef<Map<number, GainNode>>(new Map());
  const playing = useRef<Voice[]>([]);
  const restart = useRef<(() => void) | null>(null);

  const wanted = useRef(levels);
  wanted.current = levels;
  const quiet = useRef(muted);
  quiet.current = muted;
  const faded = useRef(swell);
  faded.current = swell;
  const pace = useRef({ speeds, view: timeView([], 0, speeds) });
  if (pace.current.speeds !== speeds) pace.current = { speeds, view: timeView([], 0, speeds) };

  useEffect(() => {
    if (!active) return;

    let alive = true;
    let loaded = false;
    let stopListening: (() => void) | undefined;

    const load = async (tracks: PreviewTrack[]) => {
      const controlled = new Set(wanted.current.map((level) => level.stream));
      const wanted_tracks = tracks.filter((track) => controlled.has(track.stream));

      if (wanted_tracks.length === 0) {
        setState("unavailable");
        return;
      }

      const audio = new AudioContext();
      context.current = audio;

      try {
        await Promise.all(
          wanted_tracks.map(async (track) => {
            const response = await fetch(mediaSrc(track.path));
            const bytes = await response.arrayBuffer();
            const buffer = await audio.decodeAudioData(bytes);
            if (!alive) return;

            const gain = audio.createGain();
            gain.gain.value = levelOf(wanted.current, track.stream);
            gain.connect(audio.destination);

            buffers.current.set(track.stream, buffer);
            gains.current.set(track.stream, gain);
          }),
        );
      } catch (e) {
        console.warn("Could not load the preview audio", e);
        if (alive) setState("unavailable");
        return;
      }

      if (alive) setState("live");
    };

    void (async () => {
      const { listen } = await import("@tauri-apps/api/event");
      const unlisten = await listen<AudioPreview>(
        "clip_audio_preview",
        (event) => {
          if (loaded || !samePath(event.payload.source, path)) return;
          if (event.payload.tracks.some((track) => !track.path)) return;
          loaded = true;
          void load(event.payload.tracks);
        },
      );
      if (!alive) {
        unlisten();
        return;
      }
      stopListening = unlisten;

      try {
        await prepareClipPreview(path);
      } catch (e) {
        console.warn("Could not ask for the preview audio", e);
        if (alive) setState("unavailable");
      }
    })();

    return () => {
      alive = false;
      stopListening?.();
      playing.current.forEach(silence);
      playing.current = [];
      gains.current.clear();
      buffers.current.clear();
      void context.current?.close().catch(() => {});
      context.current = null;
    };
  }, [path, active]);

  useEffect(() => {
    for (const level of levels) {
      const gain = gains.current.get(level.stream);
      if (gain) gain.gain.value = level.volume / 100;
    }
  }, [levels]);

  const timing = useMemo(
    () =>
      JSON.stringify([
        levels.map((level) => [level.stream, level.offsetSeconds, level.startSeconds, level.endSeconds]),
        muted,
      ]),
    [levels, muted],
  );

  useEffect(() => {
    restart.current?.();
  }, [speeds, swell, timing]);

  useEffect(() => {
    const element = video.current;
    if (!element || state !== "live") return;
    const spare = standby.current;

    element.muted = true;

    const stopAll = () => {
      playing.current.forEach(silence);
      playing.current = [];
    };

    const covered = () => !!spare && !spare.paused;

    const startAt = (at: number) => {
      const audio = context.current;
      if (!audio) return;
      stopAll();
      void audio.resume().catch(() => {});

      for (const [stream, buffer] of buffers.current) {
        const gain = gains.current.get(stream);
        if (!gain) continue;

        const level = wanted.current.find((one) => one.stream === stream);
        const shift = level?.offsetSeconds ?? 0;
        const opens = level?.startSeconds ?? null;
        const closes = level?.endSeconds ?? null;

        const from = opens === null ? at : Math.max(at, opens);
        const seek = from - shift;
        const enter = seek < 0 ? from - seek : from;
        const head = Math.max(seek, 0);
        if (head >= buffer.duration) continue;

        const span = closes === null ? undefined : closes - enter;
        if (span !== undefined && span <= 0) continue;

        const now = audio.currentTime;
        const { speeds, view } = pace.current;
        const delay = (seconds: number) => view.toView(seconds) - view.toView(at);
        const hush = audio.createGain();
        for (const gap of quiet.current[stream] ?? []) {
          if (gap.endSeconds <= at) continue;
          hush.gain.setValueAtTime(0, now + Math.max(0, delay(gap.startSeconds)));
          hush.gain.setValueAtTime(1, now + delay(gap.endSeconds));
        }
        const fade = audio.createGain();
        for (const [index, [delay, loud]] of faded.current(at).entries()) {
          if (index === 0) fade.gain.setValueAtTime(loud, now);
          else fade.gain.linearRampToValueAtTime(loud, now + delay);
        }
        hush.connect(fade);
        fade.connect(gain);

        const source = audio.createBufferSource();
        source.buffer = buffer;
        for (const [wait, rate] of rateSteps(speeds, view, enter)) {
          source.playbackRate.setValueAtTime(rate, now + delay(enter) + wait);
        }
        source.connect(hush);
        source.onended = () => {
          hush.disconnect();
          fade.disconnect();
        };
        source.start(now + delay(enter), head, span);
        playing.current.push({ source, hush, fade });
      }
    };

    const startAll = () => startAt(element.currentTime);

    const stopUncovered = () => {
      if (!covered()) stopAll();
    };

    const onSpareWaiting = () => {
      if (covered()) stopAll();
    };

    const onSparePlaying = () => {
      if (spare) startAt(spare.currentTime);
    };

    const onSparePause = () => {
      if (element.paused) stopAll();
    };

    restart.current = () => {
      if (!element.paused && !element.seeking) startAll();
    };

    const onSeek = () => {
      if (!element.paused) startAll();
    };

    element.addEventListener("playing", startAll);
    element.addEventListener("waiting", stopAll);
    element.addEventListener("pause", stopUncovered);
    element.addEventListener("ended", stopAll);
    element.addEventListener("seeked", onSeek);
    element.addEventListener("seeking", stopUncovered);
    spare?.addEventListener("playing", onSparePlaying);
    spare?.addEventListener("waiting", onSpareWaiting);
    spare?.addEventListener("pause", onSparePause);

    if (!element.paused) startAll();

    return () => {
      element.removeEventListener("playing", startAll);
      element.removeEventListener("waiting", stopAll);
      element.removeEventListener("pause", stopUncovered);
      element.removeEventListener("ended", stopAll);
      element.removeEventListener("seeked", onSeek);
      element.removeEventListener("seeking", stopUncovered);
      spare?.removeEventListener("playing", onSparePlaying);
      spare?.removeEventListener("waiting", onSpareWaiting);
      spare?.removeEventListener("pause", onSparePause);
      restart.current = null;
      stopAll();
      element.muted = false;
    };
  }, [standby, state, video]);

  return state;
}

function levelOf(levels: TrackLevel[], stream: number): number {
  return (levels.find((level) => level.stream === stream)?.volume ?? 100) / 100;
}

interface Voice {
  source: AudioBufferSourceNode;
  hush: GainNode;
  fade: GainNode;
}

function silence({ source, hush, fade }: Voice) {
  try {
    source.stop();
  } catch {
  }
  source.disconnect();
  hush.disconnect();
  fade.disconnect();
}
