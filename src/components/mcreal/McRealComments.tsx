import { useRef, useState } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { PlayerAvatar } from "../friends/window/PlayerAvatar";
import { canSendComment, COMMENT_MAX_LENGTH, remainingCharacters } from "../../lib/mcreal-comments";
import { likeHaptic } from "../../lib/haptics";
import { cn } from "../../lib/utils";
import { sameUuid } from "../../lib/uuid";
import type { McRealComment } from "../../types/mcreal";
import { MobileSheet } from "../../mobile/MobileSheet";
import { SheetAction } from "../../mobile/SheetAction";
import { McRealCommentRow } from "./McRealCommentRow";
import { McRealNotice } from "./McRealNotice";
import { useMcRealComments } from "./useMcRealComments";
import { useDelayedTrue } from "../../hooks/useDelayedTrue";

interface McRealCommentsProps {
  postId: string;
  locked: boolean;
  me: string | undefined;
  onCountChange: (delta: number) => void;
  confirmDelete: () => Promise<boolean>;
  onFailure: () => void;
  onReport: (comment: McRealComment) => void;
  onOpenProfile?: (comment: McRealComment) => void;
}

const LOADING_DELAY_MS = 300;
const QUICK_EMOJI = ["❤️", "🙌", "🔥", "👏", "😢", "😍", "😮", "😂"];

export function McRealComments({ postId, locked, me, onCountChange, confirmDelete, onFailure, onReport, onOpenProfile }: McRealCommentsProps) {
  const { t } = useTranslation();
  const comments = useMcRealComments(postId, onCountChange);
  const showLoading = useDelayedTrue(comments.threads.loading, LOADING_DELAY_MS, LOADING_DELAY_MS);
  const [text, setText] = useState("");
  const [replyTo, setReplyTo] = useState<McRealComment | null>(null);
  const [sending, setSending] = useState(false);
  const [actionsFor, setActionsFor] = useState<McRealComment | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  if (locked) {
    return <McRealNotice icon="solar:lock-keyhole-bold" title={t("mcreal.comments.locked.title")} body={t("mcreal.comments.locked.body")} />;
  }

  const nameOf = (comment: McRealComment) =>
    sameUuid(me, comment.author) ? t("mcreal.you") : comment.authorName ?? comment.author.slice(0, 8);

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

  const vote = (comment: McRealComment, pressed: "up" | "down") => void comments.vote(comment, pressed).catch(onFailure);

  const like = (comment: McRealComment) => {
    likeHaptic();
    if (comment.myVote !== true) vote(comment, "up");
  };

  const reply = (comment: McRealComment) => {
    setReplyTo(comment);
    inputRef.current?.focus();
  };

  const remove = async (comment: McRealComment) => {
    if (!(await confirmDelete())) return;
    await comments.remove(comment).catch(onFailure);
  };

  const threads = comments.threads.comments;

  return (
    <div className="-mx-5 flex h-full min-h-0 flex-col">
      <div className="fw-scroll min-h-0 flex-1 overflow-y-auto overscroll-contain px-4 pb-3">
        {threads.length === 0 && !comments.threads.loading && !comments.error && (
          <div className="flex flex-col items-center gap-1 py-12 text-center">
            <p className="fw-name-lg text-white">{t("mcreal.comments.empty_title")}</p>
            <p className="fw-meta text-white/50">{t("mcreal.comments.empty")}</p>
          </div>
        )}
        {comments.error && threads.length === 0 && (
          <div className="flex flex-col items-center gap-2 py-10">
            <p className="fw-meta fw-faint">{t("mcreal.error.body")}</p>
            <button type="button" className="fw-btn fw-btn-ghost" onClick={() => void comments.retry()}>
              {t("common.try_again")}
            </button>
          </div>
        )}

        <div className="space-y-5 pt-1">
          {threads.map((thread) => {
            const replies = comments.replies[thread.id];
            return (
              <div key={thread.id}>
                <McRealCommentRow comment={thread} name={nameOf(thread)} onReply={reply} onLike={like} onVote={vote} onHold={setActionsFor} onOpenProfile={onOpenProfile} />
                {(thread.replies > 0 || replies?.open) && (
                  <div className="ml-11 mt-3 space-y-4">
                    {replies?.open &&
                      replies.comments.map((item) => (
                        <McRealCommentRow key={item.id} comment={item} name={nameOf(item)} small onReply={reply} onLike={like} onVote={vote} onHold={setActionsFor} onOpenProfile={onOpenProfile} />
                      ))}
                    {thread.replies > 0 && (
                      <button
                        type="button"
                        className="flex items-center gap-3 bg-transparent fw-meta text-white/50"
                        onClick={() =>
                          replies?.open && replies.hasMore
                            ? void comments.loadMoreReplies(thread.id)
                            : comments.toggleReplies(thread.id)
                        }
                      >
                        <span className="h-px w-6 bg-white/25" />
                        {replies?.open && !replies.hasMore
                          ? t("mcreal.comments.hide_replies")
                          : t("mcreal.comments.show_replies", { count: thread.replies - (replies?.open ? replies.comments.length : 0) })}
                      </button>
                    )}
                  </div>
                )}
              </div>
            );
          })}
        </div>

        {showLoading && <p className="fw-meta fw-faint py-4 text-center">{t("common.loading")}</p>}
        {comments.threads.hasMore && !comments.threads.loading && threads.length > 0 && (
          <button type="button" className="mx-auto mt-5 flex bg-transparent fw-meta text-white/50" onClick={() => void comments.loadMoreThreads()}>
            {t("mcreal.comments.load_more")}
          </button>
        )}
      </div>

      <div className="shrink-0 border-t border-white/10 px-4 pt-2">
        {replyTo && (
          <div className="-mx-4 mb-2 flex items-center gap-2 bg-white/[0.04] px-4 py-2 fw-meta text-white/55">
            <span className="min-w-0 flex-1 truncate">{t("mcreal.comments.replying_to", { name: nameOf(replyTo) })}</span>
            <button type="button" className="bg-transparent" onClick={() => setReplyTo(null)} aria-label={t("common.cancel")}>
              <Icon icon="solar:close-circle-linear" className="h-5 w-5" />
            </button>
          </div>
        )}
        <div className="flex justify-between px-1 pb-2">
          {QUICK_EMOJI.map((emoji) => (
            <button
              key={emoji}
              type="button"
              className="bg-transparent text-2xl leading-none active:scale-90"
              onClick={() => setText((value) => value + emoji)}
            >
              {emoji}
            </button>
          ))}
        </div>
        <div className="flex items-center gap-3">
          {me && <PlayerAvatar uuid={me} size={34} />}
          <div className="flex min-w-0 flex-1 items-center rounded-full border border-white/15 bg-white/[0.07] pl-4 pr-1.5 focus-within:border-white/30 focus-within:bg-white/[0.1]">
            <input
              ref={inputRef}
              value={text}
              onChange={(e) => setText(e.target.value)}
              onKeyDown={(e) => e.key === "Enter" && void send()}
              placeholder={replyTo ? t("mcreal.comments.reply_placeholder", { name: nameOf(replyTo) }) : t("mcreal.comments.placeholder")}
              maxLength={COMMENT_MAX_LENGTH + 20}
              enterKeyHint="send"
              className="min-w-0 flex-1 bg-transparent py-2.5 fw-body !text-base text-white outline-none placeholder:text-white/40"
            />
            {canSendComment(text) && (
              <button
                type="button"
                disabled={sending}
                onPointerDown={(event) => event.preventDefault()}
                onClick={() => void send()}
                className="shrink-0 bg-transparent px-2 fw-name text-[var(--fw-accent)] disabled:opacity-50"
              >
                {t("mcreal.comments.send")}
              </button>
            )}
          </div>
        </div>
        {text.length > 0 && remainingCharacters(text) < 20 && (
          <p className={cn("fw-meta pt-1 text-right", remainingCharacters(text) < 0 ? "text-red-400" : "fw-faint")}>
            {remainingCharacters(text)}
          </p>
        )}
      </div>

      {actionsFor && (
        <MobileSheet title={nameOf(actionsFor)} onClose={() => setActionsFor(null)}>
          <div className="space-y-1 pb-1">
            <SheetAction
              icon="solar:reply-bold"
              label={t("mcreal.comments.reply")}
              onClick={() => {
                reply(actionsFor);
                setActionsFor(null);
              }}
            />
            <SheetAction
              icon={actionsFor.myVote === false ? "solar:dislike-bold" : "solar:dislike-linear"}
              label={t("mcreal.vote.down")}
              onClick={() => {
                vote(actionsFor, "down");
                setActionsFor(null);
              }}
            />
            {sameUuid(me, actionsFor.author) ? (
              <SheetAction
                icon="solar:trash-bin-trash-bold"
                label={t("mcreal.comments.delete")}
                danger
                onClick={() => {
                  const target = actionsFor;
                  setActionsFor(null);
                  void remove(target);
                }}
              />
            ) : (
              <SheetAction
                icon="solar:flag-bold"
                label={t("mcreal.report.action")}
                danger
                onClick={() => {
                  onReport(actionsFor);
                  setActionsFor(null);
                }}
              />
            )}
          </div>
        </MobileSheet>
      )}
    </div>
  );
}
