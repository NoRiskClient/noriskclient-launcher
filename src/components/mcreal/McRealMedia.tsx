import { useRef, useState } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { cn } from "../../lib/utils";
import type { McRealImageSlot, McRealPost } from "../../types/mcreal";
import { useMcRealImage } from "./useMcRealImage";

interface McRealMediaProps {
  post: McRealPost;
  locked: boolean;
  onOpen?: (slot: McRealImageSlot) => void;
  onDoubleTap?: () => void;
}

const DOUBLE_TAP_MS = 260;

function McRealPicture({ post, slot, locked, className }: { post: McRealPost; slot: McRealImageSlot; locked: boolean; className?: string }) {
  const image = useMcRealImage(post.id, slot, !locked);
  return image.url ? (
    <img src={image.url} alt="" draggable={false} className={cn("h-full w-full object-cover", className)} />
  ) : (
    <div className={cn("h-full w-full", image.failed ? "bg-black/40" : "animate-pulse bg-white/5", className)} />
  );
}

export function McRealMedia({ post, locked, onOpen, onDoubleTap }: McRealMediaProps) {
  const { t } = useTranslation();
  const [swapped, setSwapped] = useState(false);
  const [hearts, setHearts] = useState(0);
  const pendingTap = useRef<number | null>(null);
  const hasSecondary = !post.hasVideo && !locked;
  const main: McRealImageSlot = swapped ? "secondary" : "primary";
  const inset: McRealImageSlot = swapped ? "primary" : "secondary";

  return (
    <div className="themed-radius relative aspect-video w-full overflow-hidden bg-black/40">
      <button
        type="button"
        className="block h-full w-full bg-transparent"
        onClick={() => {
          if (locked) return;
          if (pendingTap.current !== null) {
            window.clearTimeout(pendingTap.current);
            pendingTap.current = null;
            setHearts((count) => count + 1);
            onDoubleTap?.();
            return;
          }
          pendingTap.current = window.setTimeout(() => {
            pendingTap.current = null;
            onOpen?.(main);
          }, DOUBLE_TAP_MS);
        }}
        disabled={locked}
      >
        <McRealPicture post={post} slot={main} locked={locked} />
      </button>

      {hasSecondary && (
        <button
          type="button"
          onClick={() => setSwapped((value) => !value)}
          className="themed-radius absolute left-2.5 top-2.5 aspect-video w-[32%] overflow-hidden border-2 border-black/60 shadow-lg"
          aria-label={t("mcreal.swap_images")}
        >
          <McRealPicture post={post} slot={inset} locked={locked} />
        </button>
      )}

      {post.hasVideo && !locked && (
        <span className="themed-radius absolute right-2.5 top-2.5 flex h-7 w-7 items-center justify-center bg-black/60">
          <Icon icon="solar:play-bold" className="h-4 w-4 text-white" />
        </span>
      )}

      {hearts > 0 && (
        <span key={hearts} className="mcreal-heart pointer-events-none absolute inset-0 flex items-center justify-center">
          <Icon icon="solar:heart-bold" className="h-24 w-24 text-red-500 drop-shadow-lg" />
        </span>
      )}

      {locked && (
        <div className="absolute inset-0 flex flex-col items-center justify-center gap-2 bg-black/35 px-6 text-center backdrop-blur-sm">
          <span className="themed-radius flex h-11 w-11 items-center justify-center bg-black/50">
            <Icon icon="solar:lock-keyhole-bold" className="h-6 w-6 text-white" />
          </span>
          <span className="fw-name text-white">{t("mcreal.locked.overlay")}</span>
        </div>
      )}
    </div>
  );
}
