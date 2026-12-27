import { useEffect, useRef, useState, type RefObject } from "react";

import { mediaSrc } from "../../utils/media-src";
import { logWarn } from "../../utils/logging-utils";
import { musicAt, type MusicStretch, type Song } from "./editor/music";
import type { LiveTime } from "./editor/Playhead";
import type { TimeView } from "./editor/shared";

const DRIFT_SECONDS = 0.12;
const CORRECT_EVERY_MS = 700;
const MOST_LEAD_SECONDS = 0.4;

const VIDEO_EVENTS = ["play", "playing", "pause", "waiting", "seeking", "seeked", "ended"];

interface Options {
  song: Song | null;
  path: string | null;
  video: RefObject<HTMLVideoElement | null>;
  standby: RefObject<HTMLVideoElement | null>;
  live: LiveTime;
  view: TimeView;
  stretch: MusicStretch;
  loudness: (seconds: number) => number;
}

function running(video: HTMLVideoElement | null): boolean {
  return !!video && !video.paused && !video.seeking && video.readyState >= 3;
}

export function useMusicPreview({ song, path, video, standby, live, view, stretch, loudness }: Options) {
  const [length, setLength] = useState<number | null>(null);
  const [failed, setFailed] = useState(false);
  const align = useRef<() => void>(() => {});
  const latest = useRef({ song, view, stretch, length, loudness });
  latest.current = { song, view, stretch, length, loudness };

  useEffect(() => {
    setLength(null);
    setFailed(false);
    if (path === null) return;

    const audio = new Audio();
    audio.preload = "auto";
    let corrected = 0;
    let lead = 0;
    let measuring = false;

    const jump = (to: number) => {
      corrected = performance.now();
      measuring = true;
      audio.currentTime = to;
    };

    const follow = () => {
      const { song, view, stretch, length, loudness } = latest.current;
      const covering = !!standby.current && !standby.current.paused;
      const now = song && musicAt(song, view, stretch, length, live.get());
      if (!now || !(covering || running(video.current))) {
        if (!audio.paused) audio.pause();
        return;
      }
      audio.volume = Math.min(1, Math.max(0, now.gain * loudness(live.get())));
      if (audio.paused) {
        jump(now.at + lead);
        void audio.play().catch((e) => {
          if ((e as Error)?.name !== "AbortError") logWarn(`Could not play the music: ${e}`);
        });
        return;
      }
      if (audio.seeking || performance.now() - corrected < CORRECT_EVERY_MS) return;
      const behind = now.at - audio.currentTime;
      if (Math.abs(behind) <= DRIFT_SECONDS) {
        measuring = false;
        return;
      }
      if (measuring) lead = Math.min(MOST_LEAD_SECONDS, Math.max(0, lead + behind));
      jump(now.at + lead);
    };
    align.current = follow;

    const onLength = () => {
      if (Number.isFinite(audio.duration) && audio.duration > 0) setLength(audio.duration);
    };
    const onError = () => {
      logWarn(`Could not load the music for the preview: ${audio.error?.message || audio.error?.code}`);
      setFailed(true);
    };
    const restart = () => {
      audio.pause();
      follow();
    };

    audio.addEventListener("durationchange", onLength);
    audio.addEventListener("error", onError);
    audio.src = mediaSrc(path);
    const sources = [video.current, standby.current];
    for (const source of sources) {
      for (const name of VIDEO_EVENTS) source?.addEventListener(name, follow);
    }
    const element = video.current;
    element?.addEventListener("seeked", restart);
    const unsubscribe = live.subscribe(follow);
    follow();

    return () => {
      align.current = () => {};
      unsubscribe();
      element?.removeEventListener("seeked", restart);
      for (const source of sources) {
        for (const name of VIDEO_EVENTS) source?.removeEventListener(name, follow);
      }
      audio.removeEventListener("durationchange", onLength);
      audio.removeEventListener("error", onError);
      audio.pause();
      audio.removeAttribute("src");
      audio.load();
    };
  }, [live, path, standby, video]);

  useEffect(() => {
    align.current();
  }, [length, loudness, song, stretch, view]);

  return { length, failed };
}
