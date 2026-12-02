import { memo, useState } from "react";
import { cn } from "../../../lib/utils";
import type { McRealImageSlot } from "../../../types/mcreal";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { PlayerAvatar } from "../../friends/window/PlayerAvatar";
import { formatLateness, minutesLate, uploadClock } from "../../../lib/mcreal";
import type { McRealPost } from "../../../types/mcreal";
import { McRealLockOverlay, McRealPicture } from "../McRealMedia";
import { McRealVotePill } from "../McRealVotePill";
import { McRealRollingNumber } from "./McRealRollingNumber";

export interface McRealSlideActions {
  onVote: (post: McRealPost, pressed: "up" | "down") => void;
  onOpenComments: (post: McRealPost) => void;
  onMore: (post: McRealPost) => void;
  onOpenProfile: (post: McRealPost) => void;
}

interface McRealSlideProps extends McRealSlideActions {
  post: McRealPost;
  isOwn: boolean;
  locked: boolean;
  near: boolean;
  active: boolean;
  bottomSpace: string;
  onSwap: (postId: string, shown: McRealImageSlot) => void;
}

const BELOW_HEADER = "calc(env(safe-area-inset-top) + 56px)";
const railButton = "themed-radius flex h-12 w-12 flex-col items-center justify-center bg-black/45 text-white";
const shadowText = "[text-shadow:0_1px_6px_rgba(0,0,0,0.6)]";

export const McRealSlide = memo(function McRealSlide({
  post,
  isOwn,
  locked,
  near,
  active,
  bottomSpace,
  onSwap,
  onVote,
  onOpenComments,
  onMore,
  onOpenProfile,
}: McRealSlideProps) {
  const { t } = useTranslation();
  const [swapped, setSwapped] = useState(false);
  const late = minutesLate(post);
  const name = isOwn ? t("mcreal.you") : post.authorName ?? post.author.slice(0, 8);
  const main: McRealImageSlot = swapped ? "secondary" : "primary";
  const inset: McRealImageSlot = swapped ? "primary" : "secondary";

  return (
    <>
      <div data-mcreal-media className="absolute inset-0 overflow-hidden bg-black">
        <div className="mcreal-backdrop">
          <McRealPicture post={post} slot={main} locked={locked} enabled={near} />
        </div>
        <div className="mcreal-stage absolute inset-x-0 top-1/2 -translate-y-1/2">
          <McRealPicture post={post} slot={main} locked={locked} enabled={near} className={cn("object-center", active && "mcreal-settle")} />
        </div>
        <div className="pointer-events-none absolute inset-x-0 top-0 h-40 bg-gradient-to-b from-black/60 to-transparent" />
        <div className="pointer-events-none absolute inset-x-0 bottom-0 h-72 bg-gradient-to-t from-black/85 via-black/40 to-transparent" />
      </div>

      {!post.hasVideo && !locked && (
        <button
          type="button"
          onClick={(event) => {
            event.stopPropagation();
            setSwapped((value) => !value);
            onSwap(post.id, inset);
          }}
          className="themed-radius absolute left-3 aspect-video w-[38%] overflow-hidden border-2 border-black/60 shadow-xl"
          style={{ top: BELOW_HEADER }}
          aria-label={t("mcreal.swap_images")}
        >
          <McRealPicture post={post} slot={inset} locked={locked} enabled={near} />
        </button>
      )}

      {post.hasVideo && !locked && (
        <span
          className="themed-radius absolute right-3 flex h-8 w-8 items-center justify-center bg-black/50"
          style={{ top: BELOW_HEADER }}
        >
          <Icon icon="solar:play-bold" className="h-4 w-4 text-white" />
        </span>
      )}

      {locked && <McRealLockOverlay />}

      <div className="absolute left-4 right-20 flex flex-col gap-2" style={{ bottom: `calc(${bottomSpace} + 12px)` }}>
        <button type="button" className="flex items-center gap-2.5 bg-transparent text-left" onClick={() => onOpenProfile(post)}>
          <PlayerAvatar uuid={post.author} name={post.authorName ?? undefined} size={36} />
          <div className="min-w-0">
            <p className={`fw-name-lg truncate ${isOwn ? "fw-accent" : "text-white"} ${shadowText}`}>{name}</p>
            <p className={`flex items-center gap-1.5 truncate fw-meta text-white/70 ${shadowText}`}>
              {late > 0 ? (
                <span className="text-amber-300">{t("mcreal.late", { time: formatLateness(late) })}</span>
              ) : (
                <span className="tabular-nums">{uploadClock(post)}</span>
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
        </button>
        {post.title && !locked && <p className={`line-clamp-2 break-words fw-body text-white ${shadowText}`}>{post.title}</p>}
      </div>

      <div className="absolute right-3 flex flex-col items-center gap-3" style={{ bottom: `calc(${bottomSpace} + 12px)` }}>
        <McRealVotePill
          vertical
          likes={post.likes}
          dislikes={post.dislikes}
          myVote={post.myVote}
          disabled={locked}
          onVote={(pressed) => onVote(post, pressed)}
        />
        <button type="button" onClick={() => onOpenComments(post)} className={railButton} aria-label={t("mcreal.comments.title")}>
          <Icon icon="solar:chat-round-dots-bold" className="h-6 w-6" />
          <McRealRollingNumber value={post.commentCount} className="fw-meta" />
        </button>
        <button type="button" onClick={() => onMore(post)} className={railButton} aria-label={t("mcreal.post.more")}>
          <Icon icon="solar:menu-dots-bold" className="h-6 w-6" />
        </button>
      </div>
    </>
  );
});
