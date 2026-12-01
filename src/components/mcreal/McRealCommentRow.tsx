import { useRef, useState, type PointerEvent } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { PlayerAvatar } from "../friends/window/PlayerAvatar";
import { createDoubleTapTracker } from "../../lib/mcreal-reel";
import { cn } from "../../lib/utils";
import type { McRealComment } from "../../types/mcreal";

const HOLD_MS = 450;

interface McRealCommentRowProps {
  comment: McRealComment;
  name: string;
  small?: boolean;
  onReply: (comment: McRealComment) => void;
  onLike: (comment: McRealComment) => void;
  onVote: (comment: McRealComment, pressed: "up" | "down") => void;
  onHold: (comment: McRealComment) => void;
  onOpenProfile?: (comment: McRealComment) => void;
}

export function McRealCommentRow({ comment, name, small = false, onReply, onLike, onVote, onHold, onOpenProfile }: McRealCommentRowProps) {
  const { t } = useTranslation();
  const [taps] = useState(createDoubleTapTracker);
  const hold = useRef<number | null>(null);
  const liked = comment.myVote === true;

  const startHold = () => {
    hold.current = window.setTimeout(() => {
      hold.current = null;
      onHold(comment);
    }, HOLD_MS);
  };
  const cancelHold = () => {
    if (hold.current !== null) window.clearTimeout(hold.current);
    hold.current = null;
  };
  const onPointerUp = (event: PointerEvent<HTMLDivElement>) => {
    cancelHold();
    if (taps.tap(event.timeStamp, event.clientX, event.clientY) === "double") onLike(comment);
  };

  const profileTap = {
    onClick: () => onOpenProfile?.(comment),
    onPointerDown: (event: PointerEvent<HTMLButtonElement>) => event.stopPropagation(),
    onPointerUp: (event: PointerEvent<HTMLButtonElement>) => event.stopPropagation(),
  };

  return (
    <div
      className="flex select-none gap-3"
      onPointerDown={startHold}
      onPointerUp={onPointerUp}
      onPointerLeave={cancelHold}
      onPointerCancel={cancelHold}
      onContextMenu={(event) => event.preventDefault()}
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
