import { useCallback, useRef, type SyntheticEvent } from "react";

import { isLinux } from "../../utils/platform";

type FrameCallbackVideo = HTMLVideoElement & {
  requestVideoFrameCallback?: (callback: () => void) => number;
};

export function useSeekFreeze() {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const frozen = useRef(false);
  const pending = useRef(0);

  const show = (visible: boolean) => {
    frozen.current = visible;
    if (canvasRef.current) canvasRef.current.style.opacity = visible ? "1" : "0";
  };

  const capture = (video: HTMLVideoElement) => {
    const canvas = canvasRef.current;
    if (!canvas || video.videoWidth === 0 || video.videoHeight === 0) return false;
    if (canvas.width !== video.videoWidth) canvas.width = video.videoWidth;
    if (canvas.height !== video.videoHeight) canvas.height = video.videoHeight;
    try {
      canvas.getContext("2d")?.drawImage(video, 0, 0, canvas.width, canvas.height);
      return true;
    } catch {
      return false;
    }
  };

  const releaseOnceShown = (video: FrameCallbackVideo) => {
    const ticket = pending.current;
    const release = () => {
      if (pending.current === ticket && frozen.current && !video.paused) show(false);
    };
    const later = () => window.setTimeout(release, 250);
    if (typeof video.requestVideoFrameCallback === "function") {
      video.requestVideoFrameCallback(() => video.requestVideoFrameCallback?.(later));
    } else {
      later();
    }
  };

  const onSeeking = useCallback((event: SyntheticEvent<HTMLVideoElement>) => {
    if (!isLinux()) return;
    pending.current += 1;
    if (frozen.current) return;
    if (capture(event.currentTarget)) show(true);
  }, []);

  const onSeeked = useCallback((event: SyntheticEvent<HTMLVideoElement>) => {
    if (!isLinux() || !frozen.current) return;
    const video = event.currentTarget as FrameCallbackVideo;
    const ticket = pending.current;
    capture(video);
    window.setTimeout(() => {
      if (pending.current === ticket && frozen.current) capture(video);
    }, 120);
    if (!video.paused) releaseOnceShown(video);
  }, []);

  const onPlay = useCallback((event: SyntheticEvent<HTMLVideoElement>) => {
    if (!isLinux() || !frozen.current) return;
    releaseOnceShown(event.currentTarget as FrameCallbackVideo);
  }, []);

  const onPlaying = useCallback((event: SyntheticEvent<HTMLVideoElement>) => {
    if (!isLinux()) return;
    if (!frozen.current) {
      capture(event.currentTarget);
      return;
    }
    releaseOnceShown(event.currentTarget as FrameCallbackVideo);
  }, []);

  return { canvasRef, onSeeking, onSeeked, onPlay, onPlaying };
}

export function SeekFreezeFrame({
  canvasRef,
  controlsInset = 0,
}: {
  canvasRef: React.RefObject<HTMLCanvasElement>;
  controlsInset?: number;
}) {
  return (
    <canvas
      ref={canvasRef}
      aria-hidden="true"
      className="pointer-events-none absolute inset-0 h-full w-full object-contain"
      style={{
        opacity: 0,
        willChange: "opacity",
        clipPath: controlsInset > 0 ? `inset(0 0 ${controlsInset}px 0)` : undefined,
      }}
    />
  );
}
