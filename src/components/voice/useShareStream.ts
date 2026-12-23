import { useCallback, useEffect, useRef, useState, type RefObject } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { openShareStream, type ShareLayer, type ShareSignal, type ShareStream, type StreamPhase } from "../../lib/share-stream";

const signal: ShareSignal = {
  watch: (sharer, offer) => invoke("share_watch", { sharer, offer }),
  unwatch: (watch) => void invoke("share_unwatch", { watch }).catch(() => {}),
  onEnded: (listener) => {
    const off = listen<{ watch: string; reason: string }>("voice:watch_ended", ({ payload }) => listener(payload.watch, payload.reason));
    return () => void off.then((unlisten) => unlisten());
  },
};

export function useShareStream(sharer: string, layer: ShareLayer, active: boolean, videoRef: RefObject<HTMLVideoElement>) {
  const [phase, setPhase] = useState<StreamPhase>("connecting");
  const stream = useRef<ShareStream | null>(null);

  useEffect(() => {
    if (!active) return;
    const video = videoRef.current;
    const opened = openShareStream(sharer, signal, {
      onPhase: setPhase,
      onMedia: (media) => {
        if (video) video.srcObject = media;
      },
    });
    stream.current = opened;
    return () => {
      opened.close();
      stream.current = null;
      if (video) video.srcObject = null;
    };
  }, [sharer, active, videoRef]);

  useEffect(() => stream.current?.setLayer(layer), [layer, active]);

  const retry = useCallback(() => stream.current?.retry(), []);
  return { phase, retry };
}
