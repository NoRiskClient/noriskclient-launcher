import { memo } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { PlayerAvatar } from "../friends/window/PlayerAvatar";
import { formatLateness, minutesLate, uploadClock } from "../../lib/mcreal";
import type { McRealImageSlot, McRealPost } from "../../types/mcreal";
import { McRealMedia } from "./McRealMedia";
import { McRealVotePill } from "./McRealVotePill";

interface McRealPostCardProps {
  post: McRealPost;
  isOwn: boolean;
  locked: boolean;
  onOpenImage: (post: McRealPost, slot: McRealImageSlot) => void;
  onVote: (post: McRealPost, pressed: "up" | "down") => void;
  onLike: (post: McRealPost) => void;
  onOpenComments: (post: McRealPost) => void;
  onMore: (post: McRealPost) => void;
}

export const McRealPostCard = memo(function McRealPostCard({
  post,
  isOwn,
  locked,
  onOpenImage,
  onVote,
  onLike,
  onOpenComments,
  onMore,
}: McRealPostCardProps) {
  const { t } = useTranslation();
  const late = minutesLate(post);
  const name = isOwn ? t("mcreal.you") : post.authorName ?? post.author.slice(0, 8);

  return (
    <article className="space-y-2.5">
      <header className="flex items-center gap-3">
        <PlayerAvatar uuid={post.author} name={post.authorName ?? undefined} size={36} />
        <div className="min-w-0 flex-1">
          <p className={isOwn ? "fw-name-lg fw-accent truncate" : "fw-name-lg fw-ink truncate"}>{name}</p>
          <p className="fw-meta fw-faint flex items-center gap-1.5 truncate">
            {late > 0 ? (
              <span className="text-amber-400">{t("mcreal.late", { time: formatLateness(late) })}</span>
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
      </header>

      <McRealMedia post={post} locked={locked} onOpen={(slot) => onOpenImage(post, slot)} onDoubleTap={() => onLike(post)} />

      {post.title && !locked && <p className="fw-name fw-muted break-words">{post.title}</p>}

      <footer className="flex items-center gap-2">
        <McRealVotePill
          likes={post.likes}
          dislikes={post.dislikes}
          myVote={post.myVote}
          disabled={locked}
          onVote={(pressed) => onVote(post, pressed)}
        />
        <button
          type="button"
          onClick={() => onOpenComments(post)}
          className="themed-radius fw-muted flex h-9 items-center gap-1.5 bg-white/5 px-3"
          aria-label={t("mcreal.comments.title")}
        >
          <Icon icon="solar:chat-round-dots-linear" className="h-5 w-5" />
          <span className="fw-name fw-num">{post.commentCount}</span>
        </button>
        <span className="flex-1" />
        <button
          type="button"
          onClick={() => onMore(post)}
          className="themed-radius fw-muted flex h-9 w-9 items-center justify-center bg-transparent"
          aria-label={t("mcreal.post.more")}
        >
          <Icon icon="solar:menu-dots-bold" className="h-5 w-5" />
        </button>
      </footer>
    </article>
  );
});
