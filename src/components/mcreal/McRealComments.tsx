import { useState } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { PlayerAvatar } from "../friends/window/PlayerAvatar";
import { canSendComment, COMMENT_MAX_LENGTH, remainingCharacters } from "../../lib/mcreal-comments";
import { sameUuid } from "../../lib/uuid";
import type { McRealComment } from "../../types/mcreal";
import { McRealVotePill } from "./McRealVotePill";
import { McRealNotice } from "./McRealNotice";
import { useMcRealComments } from "./useMcRealComments";

interface McRealCommentsProps {
  postId: string;
  locked: boolean;
  me: string | undefined;
  onCountChange: (delta: number) => void;
  confirmDelete: () => Promise<boolean>;
  onFailure: () => void;
  onReport: (comment: McRealComment) => void;
}

export function McRealComments({ postId, locked, me, onCountChange, confirmDelete, onFailure, onReport }: McRealCommentsProps) {
  const { t } = useTranslation();
  const comments = useMcRealComments(postId, onCountChange);
  const [text, setText] = useState("");
  const [replyTo, setReplyTo] = useState<McRealComment | null>(null);
  const [sending, setSending] = useState(false);

  if (locked) {
    return <McRealNotice icon="solar:lock-keyhole-bold" title={t("mcreal.comments.locked.title")} body={t("mcreal.comments.locked.body")} />;
  }

  const send = async () => {
    if (!canSendComment(text) || sending) return;
    setSending(true);
    try {
      await comments.send(text, replyTo);
      setText("");
      setReplyTo(null);
    } catch {
      onFailure();
    } finally {
      setSending(false);
    }
  };

  const remove = async (comment: McRealComment) => {
    if (!(await confirmDelete())) return;
    await comments.remove(comment).catch(onFailure);
  };

  const row = (comment: McRealComment, isReply: boolean) => (
    <div key={comment.id} className={isReply ? "flex gap-2.5 border-l border-white/10 pl-3" : "flex gap-3"}>
      <PlayerAvatar uuid={comment.author} name={comment.authorName ?? undefined} size={isReply ? 24 : 32} />
      <div className="min-w-0 flex-1">
        <p className="flex items-baseline gap-2">
          <span className={sameUuid(me, comment.author) ? "fw-name fw-accent truncate" : "fw-name fw-ink truncate"}>
            {sameUuid(me, comment.author) ? t("mcreal.you") : comment.authorName ?? comment.author.slice(0, 8)}
          </span>
          <span className="fw-meta fw-faint fw-num shrink-0">{comment.time}</span>
        </p>
        <p className="fw-name fw-muted mt-0.5 whitespace-pre-wrap break-words">{comment.text}</p>
        <div className="fw-meta mt-1.5 flex items-center gap-3">
          <McRealVotePill
            compact
            likes={comment.likes}
            dislikes={comment.dislikes}
            myVote={comment.myVote}
            onVote={(pressed) => void comments.vote(comment, pressed).catch(onFailure)}
          />
          <button type="button" className="fw-faint bg-transparent" onClick={() => setReplyTo(comment)}>
            {t("mcreal.comments.reply")}
          </button>
          {sameUuid(me, comment.author) ? (
            <button type="button" className="bg-transparent text-red-400" onClick={() => void remove(comment)}>
              {t("mcreal.comments.delete")}
            </button>
          ) : (
            <button type="button" className="fw-faint bg-transparent" onClick={() => onReport(comment)}>
              {t("mcreal.report.action")}
            </button>
          )}
        </div>
      </div>
    </div>
  );

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="fw-scroll min-h-0 flex-1 space-y-4 overflow-y-auto overscroll-contain pb-3">
        {comments.threads.comments.length === 0 && !comments.threads.loading && !comments.error && (
          <p className="fw-meta fw-faint py-6 text-center">{t("mcreal.comments.empty")}</p>
        )}
        {comments.error && comments.threads.comments.length === 0 && (
          <div className="flex flex-col items-center gap-2 py-6">
            <p className="fw-meta fw-faint">{t("mcreal.error.body")}</p>
            <button type="button" className="fw-btn fw-btn-ghost" onClick={() => void comments.retry()}>
              {t("common.try_again")}
            </button>
          </div>
        )}
        {comments.threads.comments.map((thread) => {
          const replies = comments.replies[thread.id];
          return (
            <div key={thread.id} className="space-y-2">
              {row(thread, false)}
              {thread.replies > 0 && (
                <button
                  type="button"
                  className="fw-meta fw-accent ml-11 flex items-center gap-1 bg-transparent"
                  onClick={() => comments.toggleReplies(thread.id)}
                >
                  <Icon icon={replies?.open ? "solar:alt-arrow-up-linear" : "solar:alt-arrow-down-linear"} className="h-3.5 w-3.5" />
                  {replies?.open ? t("mcreal.comments.hide_replies") : t("mcreal.comments.show_replies", { count: thread.replies })}
                </button>
              )}
              {replies?.open && (
                <div className="ml-11 space-y-2">
                  {replies.comments.map((reply) => row(reply, true))}
                  {replies.hasMore && !replies.loading && replies.comments.length > 0 && (
                    <button type="button" className="fw-meta fw-faint bg-transparent" onClick={() => void comments.loadMoreReplies(thread.id)}>
                      {t("mcreal.comments.load_more")}
                    </button>
                  )}
                </div>
              )}
            </div>
          );
        })}
        {comments.threads.loading && <p className="fw-meta fw-faint py-3 text-center">{t("common.loading")}</p>}
        {comments.threads.hasMore && !comments.threads.loading && comments.threads.comments.length > 0 && (
          <button type="button" className="fw-btn fw-btn-ghost mx-auto flex" onClick={() => void comments.loadMoreThreads()}>
            {t("mcreal.comments.load_more")}
          </button>
        )}
      </div>

      <div className="shrink-0 space-y-2 border-t border-white/10 pt-3">
        {replyTo && (
          <div className="fw-meta fw-faint flex items-center gap-2">
            <span className="min-w-0 flex-1 truncate">
              {t("mcreal.comments.replying_to", { name: replyTo.authorName ?? replyTo.author.slice(0, 8) })}
            </span>
            <button type="button" className="bg-transparent" onClick={() => setReplyTo(null)} aria-label={t("common.cancel")}>
              <Icon icon="solar:close-circle-linear" className="h-5 w-5" />
            </button>
          </div>
        )}
        <div className="flex items-center gap-2">
          <input
            value={text}
            onChange={(e) => setText(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && void send()}
            placeholder={t("mcreal.comments.placeholder")}
            maxLength={COMMENT_MAX_LENGTH + 20}
            enterKeyHint="send"
            className="fw-field fw-name min-w-0 flex-1 px-3 py-2.5 text-base"
          />
          <button
            type="button"
            disabled={!canSendComment(text) || sending}
            onClick={() => void send()}
            aria-label={t("mcreal.comments.send")}
            className="fw-btn h-11 w-11 !px-0"
          >
            <Icon icon="solar:plain-bold" className="h-5 w-5" />
          </button>
        </div>
        {text.length > 0 && (
          <p className={remainingCharacters(text) < 0 ? "fw-meta text-right text-red-400" : "fw-meta fw-faint text-right"}>
            {remainingCharacters(text)}
          </p>
        )}
      </div>
    </div>
  );
}
