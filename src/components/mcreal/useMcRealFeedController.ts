import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { canSeeOthers, useMcRealStore } from "../../store/mcreal-store";
import { useMinecraftAuthStore } from "../../store/minecraft-auth-store";
import { isLivePost } from "../../lib/mcreal";
import { likeHaptic } from "../../lib/haptics";
import { useAccountScope } from "../../hooks/useAccountScope";
import { useConfirmDialog } from "../../hooks/useConfirmDialog";
import { toast } from "../ui/GlobalToaster";
import { useMcRealFeedback } from "./useMcRealFeedback";
import type { McRealComment, McRealImageSlot, McRealPost } from "../../types/mcreal";
import { useReportFlow } from "../moderation/useReportFlow";
import { useBlockedPlayersStore } from "../../store/blocked-players-store";
import { withoutBlocked } from "../../lib/blocked-content";

export function useMcRealFeedController() {
  const { t } = useTranslation();
  const accountId = useMinecraftAuthStore((s) => s.activeAccount?.id);
  const scope = useAccountScope();
  const store = useMcRealStore();
  const { me, posts, revisit, votePost, deletePost } = store;
  const [openImage, setOpenImage] = useState<{ post: McRealPost; slot: McRealImageSlot } | null>(null);
  const [commentsFor, setCommentsFor] = useState<McRealPost | null>(null);
  const [actionsFor, setActionsFor] = useState<McRealPost | null>(null);
  const { report, block, reporting, reportSheet } = useReportFlow();
  const blocked = useBlockedPlayersStore((s) => s.players);
  const loadBlocked = useBlockedPlayersStore((s) => s.load);
  const { confirm, confirmDialog } = useConfirmDialog();
  const { failed, confirmDelete } = useMcRealFeedback(confirm);
  const unlocked = canSeeOthers(me);
  const ownPosts = useMemo(() => (me?.todaysPosts ?? []).filter(isLivePost), [me]);

  useEffect(() => {
    void revisit();
    const onVisible = () => document.visibilityState === "visible" && void revisit();
    document.addEventListener("visibilitychange", onVisible);
    return () => document.removeEventListener("visibilitychange", onVisible);
  }, [revisit, scope]);

  useEffect(() => {
    if (accountId) void loadBlocked();
  }, [loadBlocked, accountId, scope]);

  const isOwn = useCallback((post: McRealPost) => ownPosts.some((own) => own.id === post.id), [ownPosts]);
  const onVote = useCallback((post: McRealPost, pressed: "up" | "down") => void votePost(post.id, pressed).catch(failed), [votePost, failed]);
  const onLike = useCallback(
    (post: McRealPost) => {
      likeHaptic();
      if (post.myVote !== true) void votePost(post.id, "up").catch(failed);
    },
    [votePost, failed],
  );
  const onOpenImage = useCallback((post: McRealPost, slot: McRealImageSlot) => setOpenImage({ post, slot }), []);
  const isLocked = useCallback((post: McRealPost) => !unlocked && !isOwn(post), [unlocked, isOwn]);
  const reelPosts = useMemo(
    () => [...ownPosts, ...withoutBlocked(posts, blocked).filter((post) => !isOwn(post))],
    [ownPosts, posts, blocked, isOwn],
  );

  const confirmDeletePost = async (post: McRealPost) => {
    setActionsFor(null);
    if (!(await confirmDelete("post"))) return;
    try {
      await deletePost(post.id);
      toast.success(t("mcreal.post.deleted"));
    } catch {
      failed();
    }
  };

  const reportPost = useCallback(
    (post: McRealPost, comment: McRealComment | null) => {
      const author = comment ?? post;
      report({ kind: "mcreal", accused: author.author, name: author.authorName ?? author.author, postId: post.id, commentId: comment?.id ?? null });
    },
    [report],
  );

  const blockAuthor = (post: McRealPost) => {
    setActionsFor(null);
    return block({ kind: "player", accused: post.author, name: post.authorName ?? post.author });
  };

  return {
    ...store,
    accountId,
    unlocked,
    reelPosts,
    isOwn,
    isLocked,
    onVote,
    onLike,
    onOpenImage,
    openImage,
    setOpenImage,
    commentsFor,
    setCommentsFor,
    actionsFor,
    setActionsFor,
    reportPost,
    blockAuthor,
    reporting,
    reportSheet,
    confirmDeletePost,
    confirmDelete,
    failed,
    confirmDialog,
  };
}
