import { useCallback, useState, type SyntheticEvent } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";

import { isLinux } from "../../utils/platform";

function decodedFrames(video: HTMLVideoElement): number | null {
  const webkit = (video as HTMLVideoElement & { webkitDecodedFrameCount?: number }).webkitDecodedFrameCount;
  if (typeof webkit === "number") return webkit;
  const quality = video.getVideoPlaybackQuality?.();
  return quality ? quality.totalVideoFrames : null;
}

export function useUnplayableVideo() {
  const [unplayable, setUnplayable] = useState(false);
  const onError = useCallback((event: SyntheticEvent<HTMLVideoElement>) => {
    const code = event.currentTarget.error?.code;
    if (isLinux() && (code === 3 || code === 4)) setUnplayable(true);
  }, []);
  const onTimeUpdate = useCallback((event: SyntheticEvent<HTMLVideoElement>) => {
    const video = event.currentTarget;
    if (!isLinux() || video.currentTime < 1.5) return;
    const frames = decodedFrames(video);
    if (frames === 0) setUnplayable(true);
  }, []);
  return { unplayable, onError, onTimeUpdate };
}

export function UnplayableVideoHint() {
  const { t } = useTranslation();
  return (
    <div className="absolute inset-0 flex flex-col items-center justify-center gap-3 bg-black/85 p-6 text-center">
      <Icon icon="solar:videocamera-record-bold" className="h-8 w-8 text-yellow-400" />
      <p className="max-w-md font-minecraft text-sm text-white">{t("clips.player.no_decoder")}</p>
      <div className="flex max-w-md flex-col gap-1 text-left font-mono text-[11px] text-white/80">
        <span>Fedora: sudo dnf swap noopenh264 openh264</span>
        <span>Ubuntu / Debian: sudo apt install gstreamer1.0-libav</span>
        <span>Arch: sudo pacman -S gst-libav</span>
      </div>
      <p className="max-w-md font-minecraft text-xs text-white/60">{t("clips.player.no_decoder_restart")}</p>
    </div>
  );
}
