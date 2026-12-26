import { isLinux } from "../../utils/platform";

export function stillVideo(src: string): HTMLVideoElement {
  const video = document.createElement("video");
  video.muted = true;
  video.preload = "auto";
  video.crossOrigin = "anonymous";
  if (isLinux()) {
    video.style.cssText = "position:fixed;left:0;top:0;width:1px;height:1px;visibility:hidden;pointer-events:none";
    document.body.append(video);
  }
  video.src = src;
  return video;
}
