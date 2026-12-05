import { useState, type MouseEvent, type PointerEvent } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { PlayerAvatar } from "../friends/window/PlayerAvatar";
import { createDoubleTapTracker } from "../../lib/mcreal-reel";
import { cn } from "../../lib/utils";
import { isMobile } from "../../lib/platform";
import { useLongPress } from "../../hooks/useLongPress";
import type { McRealComment } from "../../types/mcreal";

interface McRealCommentRowProps {
  comment: McRealComment;
  name: string;
  small?: boolean;
  onReply: (comment: McRealComment) => void;
  onLike: (comment: McRealComment) => void;
  onVote: (comment: McRealComment, pressed: "up" | "down") => void;
  onMenu: (comment: McRealComment, event?: MouseEvent) => void;
  onOpenProfile?: (comment: McRealComment) => void;
}

export function McRealCommentRow({ comment, name, small = false, onReply, onLike, onVote, onMenu, onOpenProfile }: McRealCommentRowProps) {
  const { t } = useTranslation();
  const [taps] = useState(createDoubleTapTracker);
  const longPress = useLongPress(isMobile ? () => onMenu(comment) : undefined);
  const liked = comment.myVote === true;

  const onPointerUp = (event: PointerEvent<HTMLDivElement>) => {
    longPress.onPointerUp?.();
    if (taps.tap(event.timeStamp, event.clientX, event.clientY) === "double") onLike(comment);
  };

  const profileTap = {
    onClick: () => onOpenProfile?.(comment),
    onPointerDown: (event: PointerEvent<HTMLButtonElement>) => event.stopPropagation(),
    onPointerUp: (event: PointerEvent<HTMLButtonElement>) => event.stopPropagation(),
  };

  return (
    <div
      className="group flex select-none gap-3"
      {...longPress}
      onPointerUp={onPointerUp}
      onContextMenu={(event) => (isMobile ? event.preventDefault() : onMenu(comment, event))}
    >
      <button type="button" className="h-fit shrink-0 bg-transparent" {...profileTap} aria-label={name}>
        <PlayerAvatar uuid={comment.author} name={comment.authorName ?? undefined} size={small ? 26 : 34} />
      </button>
      <div className="min-w-0 flex-1">
        <p className="flex items-baseline gap-2">
          <button type="button" className="fw-name truncate bg-transparent text-white" {...profileTap}>{name}</button>
          <span className="shrink-0 fw-micro tabular-nums text-white/40">{comment.time}</span>
        </p>
        <p className="mt-1 whitespace-pre-wrap break-words fw-body text-white">{comment.text}</p>
        <button type="button" className="mt-1.5 bg-transparent fw-meta text-white/50" onClick={() => onReply(comment)}>
          {t("mcreal.comments.reply")}
        </button>
      </div>
      {!isMobile && (
        <button
          type="button"
          className="h-fit shrink-0 bg-transparent pt-1 text-white/45 opacity-0 transition-opacity hover:text-white focus-visible:opacity-100 group-hover:opacity-100"
          onClick={(event) => onMenu(comment, event)}
          onPointerDown={(event) => event.stopPropagation()}
          onPointerUp={(event) => event.stopPropagation()}
          aria-label={t("moderation.more_options")}
          title={t("moderation.more_options")}
        >
          <Icon icon="solar:menu-dots-bold" className="h-4 w-4" />
        </button>
      )}
      <button
        type="button"
        className="flex w-8 shrink-0 flex-col items-center gap-0.5 bg-transparent pt-1"
        onClick={() => onVote(comment, "up")}
        onPointerDown={(event) => event.stopPropagation()}
        onPointerUp={(event) => event.stopPropagation()}
        aria-label={t("mcreal.vote.up")}
        aria-pressed={liked}
      >
        <Icon
          key={liked ? "on" : "off"}
          icon={liked ? "solar:heart-bold" : "solar:heart-linear"}
          className={cn("h-4 w-4", liked ? "mcreal-heart-pop text-red-500" : "text-white/45")}
        />
        {comment.likes > 0 && <span className="fw-micro tabular-nums text-white/45">{comment.likes}</span>}
      </button>
    </div>
  );
}
