import type React from "react";

export function handleIconImgLoad(e: React.SyntheticEvent<HTMLImageElement>) {
  const img = e.currentTarget;
  if (img.naturalWidth === 0) return;
  img.style.imageRendering = img.naturalWidth <= 64 ? "pixelated" : "auto";
  img.style.objectPosition = img.naturalHeight > img.naturalWidth ? "top" : "center";
}

const firstFrames = new Map<string, Promise<string>>();

function loadFirstFrame(url: string): Promise<string> {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.crossOrigin = "anonymous";
    img.onload = () => {
      const size = img.naturalWidth;
      if (img.naturalHeight <= size) return resolve(url);
      const canvas = document.createElement("canvas");
      canvas.width = canvas.height = size;
      const ctx = canvas.getContext("2d");
      if (!ctx) return resolve(url);
      ctx.drawImage(img, 0, 0, size, size, 0, 0, size, size);
      resolve(canvas.toDataURL());
    };
    img.onerror = () => reject(new Error(`texture failed to load: ${url}`));
    img.src = url;
  });
}

export function firstFrameUrl(url: string): Promise<string> {
  let frame = firstFrames.get(url);
  if (!frame) {
    frame = loadFirstFrame(url);
    frame.catch(() => firstFrames.delete(url));
    firstFrames.set(url, frame);
  }
  return frame;
}
