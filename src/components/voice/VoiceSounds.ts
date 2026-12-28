import { useEffect } from "react";
import { listen } from "@tauri-apps/api/event";
import { useVoiceStore } from "../../store/voice-store";
import { IDLE_VOICE } from "../../lib/voice-call";
import { endCue, ringTone, voiceCues, type RingTone, type VoiceCue } from "../../lib/voice-sounds";

function volume(): number {
  return useVoiceStore.getState().soundVolume / 100;
}

function sound(name: VoiceCue | RingTone): HTMLAudioElement {
  const audio = new Audio(`/sounds/voice/${name}.ogg`);
  audio.volume = volume();
  return audio;
}

export function playVoiceCue(cue: VoiceCue) {
  void sound(cue)
    .play()
    .catch(() => {});
}

export function VoiceSounds() {
  useEffect(() => {
    let loop: HTMLAudioElement | null = null;
    let looping: RingTone | null = null;

    const syncLoop = () => {
      const tone = ringTone(useVoiceStore.getState().view);
      if (tone === looping) return;
      loop?.pause();
      looping = tone;
      loop = tone ? sound(tone) : null;
      if (!loop) return;
      loop.loop = true;
      void loop.play().catch(() => {});
    };

    const offStore = useVoiceStore.subscribe((state, prev) => {
      if (state.view !== prev.view) {
        if (prev.view !== IDLE_VOICE) voiceCues(prev.view, state.view).forEach(playVoiceCue);
        syncLoop();
      }
      if (loop && state.soundVolume !== prev.soundVolume) loop.volume = volume();
    });
    const offEnds = [
      listen<{ reason: string }>("voice:ended", ({ payload }) => {
        const cue = endCue(payload.reason);
        if (cue) playVoiceCue(cue);
      }),
      ...["voice:missed", "voice:no_answer"].map((event) => listen(event, () => playVoiceCue("call_declined"))),
    ];
    syncLoop();

    return () => {
      offStore();
      loop?.pause();
      offEnds.forEach((pending) => void pending.then((off) => off()));
    };
  }, []);
  return null;
}
