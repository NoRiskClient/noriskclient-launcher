import { useCallback, useEffect, useState } from "react";
import {
  addMcRealComment,
  deleteMcRealComment,
  getMcRealComments,
  voteMcRealComment,
} from "../../services/mcreal-service";
import { commentsRemovedWith, mergeComments, replyThreadOf } from "../../lib/mcreal-comments";
import { withoutBlocked } from "../../lib/blocked-content";
import { useBlockedPlayersStore } from "../../store/blocked-players-store";
import { nextVote, withVote } from "../../lib/mcreal-votes";
import { createLatestRequestGuard } from "../../lib/mcreal-feed";
import type { McRealComment } from "../../types/mcreal";

const PAGE_SIZE = 25;

interface CommentList {
  comments: McRealComment[];
  page: number;
  hasMore: boolean;
  loading: boolean;
}

const emptyList = (): CommentList => ({ comments: [], page: -1, hasMore: true, loading: false });

export function useMcRealComments(postId: string, onCountChange: (delta: number) => void) {
  const [threads, setThreads] = useState<CommentList>(emptyList);
  const [replies, setReplies] = useState<Record<string, CommentList & { open: boolean }>>({});
  const [error, setError] = useState<string | null>(null);
  const blocked = useBlockedPlayersStore((s) => s.players);
  const [requests] = useState(createLatestRequestGuard);

  const loadThreads = useCallback(
    async (page: number) => {
      const request = requests.begin();
      setThreads((list) => ({ ...list, loading: true }));
      try {
        const result = await getMcRealComments(postId, page, null);
        if (!requests.isCurrent(request)) return;
        setThreads((list) => ({
          comments: page === 0 ? result.comments : mergeComments(list.comments, result.comments, "append"),
          page,
          hasMore: result.comments.length >= PAGE_SIZE,
          loading: false,
        }));
        setError(null);
      } catch (err) {
        if (requests.isCurrent(request)) {
          setThreads((list) => ({ ...list, loading: false }));
          setError(String(err));
        }
      }
    },
    [postId, requests],
  );

  useEffect(() => {
    setThreads(emptyList());
    setReplies({});
    void loadThreads(0);
  }, [loadThreads]);

  const loadReplies = async (threadId: string, page: number) => {
    setReplies((all) => ({ ...all, [threadId]: { ...(all[threadId] ?? emptyList()), open: true, loading: true } }));
    try {
      const result = await getMcRealComments(postId, page, threadId);
      setReplies((all) => {
        const shown = all[threadId]?.comments ?? [];
        return {
          ...all,
          [threadId]: {
            comments: page === 0 ? result.comments : mergeComments(shown, result.comments, "append"),
            page,
            hasMore: result.comments.length >= PAGE_SIZE,
            loading: false,
            open: true,
          },
        };
      });
    } catch (err) {
      setReplies((all) => ({ ...all, [threadId]: { ...(all[threadId] ?? emptyList()), loading: false, open: true } }));
      setError(String(err));
    }
  };

  const toggleReplies = (threadId: string) => {
    const list = replies[threadId];
    if (list?.open) {
      setReplies((all) => ({ ...all, [threadId]: { ...list, open: false } }));
    } else if (list && list.page >= 0) {
      setReplies((all) => ({ ...all, [threadId]: { ...list, open: true } }));
    } else {
      void loadReplies(threadId, 0);
    }
  };

  const updateComment = (commentId: string, change: (comment: McRealComment) => McRealComment) => {
    setThreads((list) => ({ ...list, comments: list.comments.map((c) => (c.id === commentId ? change(c) : c)) }));
    setReplies((all) =>
      Object.fromEntries(
        Object.entries(all).map(([thread, list]) => [
          thread,
          { ...list, comments: list.comments.map((c) => (c.id === commentId ? change(c) : c)) },
        ]),
      ),
    );
  };

  const send = async (text: string, replyTo: McRealComment | null) => {
    const threadId = replyTo ? replyThreadOf(replyTo) : null;
    const comment = await addMcRealComment(postId, text, threadId);
    if (threadId) {
      updateComment(threadId, (thread) => ({ ...thread, replies: thread.replies + 1 }));
      setReplies((all) => {
        const list = all[threadId] ?? { ...emptyList(), page: 0, hasMore: false };
        return { ...all, [threadId]: { ...list, open: true, comments: mergeComments(list.comments, [comment], "append") } };
      });
    } else {
      setThreads((list) => ({ ...list, comments: mergeComments(list.comments, [comment], "prepend") }));
    }
    onCountChange(1);
  };

  const remove = async (comment: McRealComment) => {
    await deleteMcRealComment(comment.id);
    const removed = commentsRemovedWith(comment);
    if (comment.parentId) {
      const threadId = comment.parentId;
      updateComment(threadId, (thread) => ({ ...thread, replies: Math.max(0, thread.replies - 1) }));
      setReplies((all) => ({
        ...all,
        [threadId]: { ...all[threadId], comments: all[threadId].comments.filter((c) => c.id !== comment.id) },
      }));
    } else {
      setThreads((list) => ({ ...list, comments: list.comments.filter((c) => c.id !== comment.id) }));
    }
    onCountChange(-removed);
  };

  const vote = async (comment: McRealComment, pressed: "up" | "down") => {
    const next = nextVote(comment.myVote, pressed);
    updateComment(comment.id, (c) => withVote(c, next));
    try {
      await voteMcRealComment(comment.id, next);
    } catch (err) {
      updateComment(comment.id, () => comment);
      throw err;
    }
  };

  const visible = <T extends CommentList>(list: T): T => ({ ...list, comments: withoutBlocked(list.comments, blocked) });

  return {
    threads: visible(threads),
    replies: Object.fromEntries(Object.entries(replies).map(([thread, list]) => [thread, visible(list)])),
    error,
    loadMoreThreads: () => !threads.loading && threads.hasMore && loadThreads(threads.page + 1),
    loadMoreReplies: (threadId: string) => loadReplies(threadId, (replies[threadId]?.page ?? -1) + 1),
    retry: () => loadThreads(0),
    toggleReplies,
    send,
    remove,
    vote,
  };
}
