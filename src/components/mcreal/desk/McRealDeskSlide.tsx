import { memo, useState } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { PlayerAvatar } from "../../friends/window/PlayerAvatar";
import { formatLateness, minutesLate, uploadClock } from "../../../lib/mcreal";
import type { McRealImageSlot, McRealPost } from "../../../types/mcreal";
import { McRealLockOverlay, McRealPicture } from "../McRealMedia";

interface McRealDeskSlideProps {
  post: McRealPost;
  isOwn: boolean;
  locked: boolean;
  active: boolean;
  onSwap: (postId: string, shown: McRealImageSlot) => void;
}

export const McRealDeskSlide = memo(function McRealDeskSlide({ post, isOwn, locked, active, onSwap }: McRealDeskSlideProps) {
  const { t } = useTranslation();
  const [swapped, setSwapped] = useState(false);
  const late = minutesLate(post);
  const name = isOwn ? t("mcreal.you") : post.authorName ?? post.author.slice(0, 8);
  const main: McRealImageSlot = swapped ? "secondary" : "primary";
  const inset: McRealImageSlot = swapped ? "primary" : "secondary";

  return (
    <>
      <div data-mcreal-media className="absolute inset-0">
        <McRealPicture post={post} slot={main} locked={locked} />
      </div>

      {!post.hasVideo && !locked && (
        <button
          type="button"
          onPointerDown={(event) => event.stopPropagation()}
          onClick={(event) => {
            event.stopPropagation();
            setSwapped((value) => !value);
            onSwap(post.id, inset);
          }}
          className="themed-radius absolute left-4 top-4 aspect-video w-[22%] overflow-hidden border-2 border-black/60 shadow-xl transition-all hover:scale-[1.03] hover:border-white/40"
          aria-label={t("mcreal.swap_images")}
        >
          <McRealPicture post={post} slot={inset} locked={locked} />
        </button>
      )}

      {post.hasVideo && !locked && (
        <span className="themed-radius absolute left-4 top-4 flex h-8 w-8 items-center justify-center bg-black/50">
          <Icon icon="solar:play-bold" className="h-4 w-4 text-white" />
        </span>
      )}

      {locked && <McRealLockOverlay />}

      <div
        className={`pointer-events-none absolute inset-x-0 bottom-0 flex flex-col gap-2 bg-gradient-to-t from-black/85 via-black/40 to-transparent px-5 pb-4 pt-16 transition-opacity duration-300 ${
          active ? "opacity-100" : "opacity-0"
        }`}
      >
        <div className="flex w-[70%] items-center gap-2.5">
          <PlayerAvatar uuid={post.author} name={post.authorName ?? undefined} size={36} />
          <div className="min-w-0">
            <p className={`fw-name-lg truncate ${isOwn ? "fw-accent" : "text-white"}`}>{name}</p>
            <p className="fw-meta flex items-center gap-1.5 truncate text-white/75">
              {late > 0 ? (
                <span className="text-amber-300">{t("mcreal.late", { time: formatLateness(late) })}</span>
              ) : (
                <span className="fw-num">{uploadClock(post)}</span>
              )}
              {post.serverIp && (
                <>
                  <span aria-hidden>·</span>
                  <span className="truncate">{post.serverIp}</span>
                </>
              )}
              {post.friendsOnly && (
                <Icon icon="solar:users-group-rounded-bold" className="h-3.5 w-3.5 shrink-0" aria-label={t("mcreal.friends_only")} />
              )}
            </p>
          </div>
        </div>
        {post.title && !locked && <p className="fw-name line-clamp-2 w-[70%] break-words text-white">{post.title}</p>}
      </div>
    </>
  );
});
