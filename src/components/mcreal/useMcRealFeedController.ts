import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { canSeeOthers, useMcRealStore } from "../../store/mcreal-store";
import { useMinecraftAuthStore } from "../../store/minecraft-auth-store";
import { isLivePost } from "../../lib/mcreal";
import { likeHaptic } from "../../lib/haptics";
import { reportMcReal } from "../../services/mcreal-service";
import { useConfirmDialog } from "../../hooks/useConfirmDialog";
import { toast } from "../ui/GlobalToaster";
import { useMcRealFeedback } from "./useMcRealFeedback";
import type { McRealComment, McRealImageSlot, McRealPost } from "../../types/mcreal";
import type { ReportReason } from "../../types/report";

export function useMcRealFeedController() {
  const { t } = useTranslation();
  const accountId = useMinecraftAuthStore((s) => s.activeAccount?.id);
  const store = useMcRealStore();
  const { me, posts, revisit, votePost, deletePost } = store;
  const [openImage, setOpenImage] = useState<{ post: McRealPost; slot: McRealImageSlot } | null>(null);
  const [commentsFor, setCommentsFor] = useState<McRealPost | null>(null);
  const [actionsFor, setActionsFor] = useState<McRealPost | null>(null);
  const [reportFor, setReportFor] = useState<{ post: McRealPost; comment: McRealComment | null } | null>(null);
  const { confirm, confirmDialog } = useConfirmDialog();
  const { failed, confirmDelete } = useMcRealFeedback(confirm);
  const unlocked = canSeeOthers(me);
  const ownPosts = useMemo(() => (me?.todaysPosts ?? []).filter(isLivePost), [me]);

  useEffect(() => {
    void revisit();
    const onVisible = () => document.visibilityState === "visible" && void revisit();
    document.addEventListener("visibilitychange", onVisible);
    return () => document.removeEventListener("visibilitychange", onVisible);
  }, [revisit, accountId]);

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
  const reelPosts = useMemo(() => [...ownPosts, ...posts.filter((post) => !isOwn(post))], [ownPosts, posts, isOwn]);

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

  const sendReport = async (reasons: ReportReason[], note: string) => {
    if (!reportFor) return;
    const accused = reportFor.comment?.author ?? reportFor.post.author;
    try {
      await reportMcReal(accused, reportFor.post.id, reportFor.comment?.id ?? null, reasons, note);
      toast.success(t("mcreal.report.sent"));
      setReportFor(null);
    } catch {
      failed();
    }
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
    reportFor,
    setReportFor,
    confirmDeletePost,
    sendReport,
    confirmDelete,
    failed,
    confirmDialog,
  };
}
