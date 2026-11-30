import { useState } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { cn } from "../../lib/utils";
import type { McRealImageSlot, McRealPost } from "../../types/mcreal";
import { useMcRealImage } from "./useMcRealImage";

interface McRealPictureProps {
  post: McRealPost;
  slot: McRealImageSlot;
  locked: boolean;
  enabled?: boolean;
  className?: string;
}

export function McRealPicture({ post, slot, locked, enabled = true, className }: McRealPictureProps) {
  const image = useMcRealImage(post.id, slot, !locked, enabled);
  const [loadedUrl, setLoadedUrl] = useState<string | null>(null);
  return image.url ? (
    <img
      src={image.url}
      alt=""
      draggable={false}
      decoding="async"
      onLoad={() => setLoadedUrl(image.url)}
      className={cn("h-full w-full object-cover transition-opacity duration-300", loadedUrl === image.url ? "opacity-100" : "opacity-0", className)}
    />
  ) : (
    <div className={cn("h-full w-full", image.failed ? "bg-black/40" : "animate-pulse bg-white/5", className)} />
  );
}

export function McRealLockOverlay() {
  const { t } = useTranslation();
  return (
    <div className="absolute inset-0 flex flex-col items-center justify-center gap-2 bg-black/35 px-6 text-center backdrop-blur-sm">
      <span className="themed-radius flex h-11 w-11 items-center justify-center bg-black/50">
        <Icon icon="solar:lock-keyhole-bold" className="h-6 w-6 text-white" />
      </span>
      <span className="fw-name text-white">{t("mcreal.locked.overlay")}</span>
    </div>
  );
}
