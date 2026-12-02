import React, { useEffect, useRef, useState } from "react";
import { useBackgroundEffectStore } from "../../store/background-effect-store";
import { backgroundMediaSrc } from "../../services/background-media-service";
import { logError } from "../../utils/logging-utils";
import type { ThemeBackground } from "../../store/launcher-theme-store";

interface Props {
  activeTab: string;
  // A theme's background instead of the user's own
  media?: ThemeBackground | null;
}

// Themes show full, sharp and on the play screen only
const themeMediaSettings = (media: ThemeBackground) => ({
  customMediaUrl: media.url,
  customMediaType: media.type,
  customMediaOpacity: 1,
  customMediaBlur: 0,
  customMediaQuality: "high" as const,
  customMediaOnlyOnPlay: true,
});

export default function CustomMediaBackground({ activeTab, media }: Props) {
  const custom = useBackgroundEffectStore();
  const { customMediaUrl, customMediaType, customMediaOpacity, customMediaBlur, customMediaQuality, customMediaOnlyOnPlay } =
    media ? themeMediaSettings(media) : custom;
  // Local files go through the asset protocol, theme media is a web URL
  const mediaSrc = !customMediaUrl ? "" : /^https?:\/\//i.test(customMediaUrl) ? customMediaUrl : backgroundMediaSrc(customMediaUrl);
  const videoRef = useRef<HTMLVideoElement>(null);
  const [mediaError, setMediaError] = useState(false);

  const hiddenByTab = customMediaOnlyOnPlay && activeTab !== "play";

  useEffect(() => {
    setMediaError(false);
  }, [customMediaUrl]);

  useEffect(() => {
    if (customMediaType !== "video") return;

    const tryPlay = () => {
      if (videoRef.current && !hiddenByTab && document.hasFocus()) {
        videoRef.current.play().catch((e) => logError(`[CustomMediaBackground] video play failed: ${e}`));
      }
    };

    const handleBlur = () => {
      videoRef.current?.pause();
    };

    window.addEventListener("focus", tryPlay);
    window.addEventListener("blur", handleBlur);

    if (hiddenByTab) {
      videoRef.current?.pause();
    } else {
      tryPlay();
    }

    return () => {
      window.removeEventListener("focus", tryPlay);
      window.removeEventListener("blur", handleBlur);
    };
  }, [customMediaType, customMediaUrl, hiddenByTab]);

  if (!customMediaUrl || !customMediaType || mediaError) return null;

  const getQualityStyles = (): React.CSSProperties => {
    switch (customMediaQuality) {
      case "low":
        return {
          width: "50%",
          height: "50%",
          transform: "scale(2)",
          transformOrigin: "top left",
          imageRendering: "pixelated",
        };
      case "medium":
        return {
          width: "75%",
          height: "75%",
          transform: "scale(1.3333)",
          transformOrigin: "top left",
        };
      case "high":
      default:
        return {
          width: "100%",
          height: "100%",
        };
    }
  };

  const mediaStyles = getQualityStyles();

  const handleMediaError = () => {
    logError(`[CustomMediaBackground] failed to load media: ${customMediaUrl}`);
    setMediaError(true);
  };

  return (
    <div
      className="absolute inset-0 z-0 pointer-events-none"
      style={{
        opacity: customMediaOpacity,
        transition: "opacity 0.3s ease",
        display: hiddenByTab ? "none" : undefined,
        filter: customMediaBlur > 0 ? `blur(${customMediaBlur}px)` : undefined,
        transform: customMediaBlur > 0 ? `scale(${1 + customMediaBlur * 0.006})` : undefined,
      }}
    >
      {customMediaType === "video" ? (
        <video
          ref={videoRef}
          src={mediaSrc}
          autoPlay
          loop
          muted
          playsInline
          onError={handleMediaError}
          className="object-cover"
          style={mediaStyles}
        />
      ) : (
        <img
          src={mediaSrc}
          alt="Custom Background"
          onError={handleMediaError}
          className="object-cover"
          style={mediaStyles}
        />
      )}
    </div>
  );
}
