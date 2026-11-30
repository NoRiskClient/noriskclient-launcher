import { useCallback, useEffect, useMemo, useState } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { canSeeOthers, useMcRealStore } from "../../../store/mcreal-store";
import { useMinecraftAuthStore } from "../../../store/minecraft-auth-store";
import { isLivePost } from "../../../lib/mcreal";
import { MCREAL_FEEDS, MCREAL_SORTS, type McRealComment, type McRealImageSlot, type McRealPost, type McRealReportReason } from "../../../types/mcreal";
import { McRealReel } from "../../../components/mcreal/reel/McRealReel";
import { McRealLightbox } from "../../../components/mcreal/McRealLightbox";
import { McRealComments } from "../../../components/mcreal/McRealComments";
import { McRealNotice } from "../../../components/mcreal/McRealNotice";
import { McRealReportForm } from "../../../components/mcreal/McRealReportForm";
import { toast } from "../../../components/ui/GlobalToaster";
import { useConfirmDialog } from "../../../hooks/useConfirmDialog";
import { useMcRealFeedback } from "../../../components/mcreal/useMcRealFeedback";
import { reportMcReal } from "../../../services/mcreal-service";
import { MobileSheet } from "../../MobileSheet";
import { likeHaptic } from "../../../lib/haptics";
import { MOBILE_TAB_BAR_SPACE } from "../../MobileTabBar";
import "../../../components/friends/window/friends-window.css";

export function McRealScreen() {
  const { t } = useTranslation();
  const accountId = useMinecraftAuthStore((s) => s.activeAccount?.id);
  const { me, feed, sort, posts, hasMore, loading, error, refresh, revisit, reelIndex, rememberReelIndex, loadMore, chooseFeed, chooseSort, votePost, deletePost, countComments } =
    useMcRealStore();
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
  const onLoadMore = useCallback(() => void loadMore(), [loadMore]);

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

  const sendReport = async (reasons: McRealReportReason[], note: string) => {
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

  const showEmpty = !loading && !error && reelPosts.length === 0;

  return (
    <div className="fw-root relative h-full overflow-hidden !border-0 !bg-black !bg-none">
      <McRealReel
        posts={reelPosts}
        isOwn={isOwn}
        locked={isLocked}
        hasMore={hasMore}
        loading={loading}
        resetKey={`${feed}:${sort}:${accountId ?? ""}`}
        bottomSpace={MOBILE_TAB_BAR_SPACE}
        startIndex={reelIndex}
        onIndexChange={rememberReelIndex}
        onLoadMore={onLoadMore}
        onLike={onLike}
        onOpenImage={onOpenImage}
        onVote={onVote}
        onOpenComments={setCommentsFor}
        onMore={setActionsFor}
        end={
          hasMore || loading ? (
            <p className="fw-meta text-white/60">{t("common.loading")}</p>
          ) : (
            <div className="flex flex-col items-center gap-2 text-center">
              <span className="themed-radius flex h-12 w-12 items-center justify-center bg-white/10 text-white">
                <Icon icon="solar:check-circle-bold" className="h-7 w-7" />
              </span>
              <p className="fw-name-lg text-white">{t("mcreal.end")}</p>
              <p className="fw-meta text-white/60">{t("mcreal.empty.body")}</p>
            </div>
          )
        }
      />

      <header
        className="pointer-events-none absolute inset-x-0 top-0 bg-gradient-to-b from-black/60 to-transparent px-4 pb-6"
        style={{ paddingTop: "calc(env(safe-area-inset-top) + 8px)" }}
      >
        <div className="flex items-center gap-3">
          <span className="flex w-12 items-center gap-1 text-amber-400">
            {!!me?.streakDays && (
              <>
                <Icon icon="solar:fire-bold" className="h-5 w-5" />
                <span className="fw-name fw-num">{me.streakDays}</span>
              </>
            )}
          </span>
          <nav className="pointer-events-auto flex flex-1 justify-center gap-5">
            {MCREAL_FEEDS.map((option) => (
              <button
                key={option}
                type="button"
                onClick={() => void chooseFeed(option)}
                className={`relative bg-transparent pb-1.5 text-[15px] [text-shadow:0_1px_6px_rgba(0,0,0,0.6)] ${
                  option === feed ? "font-semibold text-white" : "text-white/60"
                }`}
              >
                {t(`mcreal.feed.${option}`)}
                {option === feed && <span className="themed-radius absolute inset-x-1/4 bottom-0 h-[3px] bg-[var(--fw-accent)]" />}
              </button>
            ))}
          </nav>
          <label className="pointer-events-auto relative flex h-10 w-12 items-center justify-end text-white">
            <Icon icon="solar:sort-vertical-bold" className="h-6 w-6 drop-shadow" />
            <select
              value={sort}
              onChange={(e) => void chooseSort(e.target.value as typeof sort)}
              className="absolute inset-0 opacity-0"
              aria-label={t("mcreal.sort.label")}
            >
              {MCREAL_SORTS.map((option) => (
                <option key={option} value={option}>
                  {t(`mcreal.sort.${option}`)}
                </option>
              ))}
            </select>
          </label>
        </div>
        {me && !unlocked && !me.punishment && (
          <div className="pointer-events-auto mt-3">
            <McRealNotice icon="solar:lock-keyhole-bold" title={t("mcreal.locked.title")} body={t("mcreal.locked.body")} />
          </div>
        )}
      </header>

      {(me?.punishment || showEmpty || (error && !loading && reelPosts.length === 0)) && (
        <div className="absolute inset-0 flex items-center justify-center px-8" style={{ paddingBottom: MOBILE_TAB_BAR_SPACE }}>
          {me?.punishment ? (
            <McRealNotice icon="solar:forbidden-circle-bold" title={t("mcreal.punished.title")} body={me.punishment.reason} />
          ) : error ? (
            <div className="flex flex-col items-center gap-2 text-center">
              <p className="fw-name-lg text-white">{t("mcreal.error.title")}</p>
              <p className="fw-meta text-white/60">{t("mcreal.error.body")}</p>
              <button type="button" className="fw-btn fw-btn-ghost mt-2" onClick={() => void refresh()}>
                {t("common.try_again")}
              </button>
            </div>
          ) : (
            <div className="flex flex-col items-center gap-1 text-center">
              <p className="fw-name-lg text-white">{t("mcreal.empty.title")}</p>
              <p className="fw-meta text-white/60">{t("mcreal.empty.body")}</p>
            </div>
          )}
        </div>
      )}

      {openImage && (
        <McRealLightbox
          post={openImage.post}
          slot={openImage.slot}
          onClose={() => setOpenImage(null)}
          onLike={onLike}
          onToggleLike={(post) => onVote(post, "up")}
        />
      )}

      {commentsFor && (
        <MobileSheet tall title={t("mcreal.comments.title")} onClose={() => setCommentsFor(null)}>
          <McRealComments
            postId={commentsFor.id}
            locked={!unlocked && !isOwn(commentsFor)}
            me={accountId}
            onCountChange={(delta) => countComments(commentsFor.id, delta)}
            confirmDelete={() => confirmDelete("comments")}
            onFailure={failed}
            onReport={(comment) => setReportFor({ post: commentsFor, comment })}
          />
        </MobileSheet>
      )}

      {actionsFor && (
        <MobileSheet title={t("mcreal.post.more")} onClose={() => setActionsFor(null)}>
          {isOwn(actionsFor) ? (
            <button type="button" className="fw-btn w-full justify-center !text-red-400" onClick={() => void confirmDeletePost(actionsFor)}>
              <Icon icon="solar:trash-bin-trash-bold" className="h-5 w-5" />
              {t("mcreal.post.delete")}
            </button>
          ) : (
            <button
              type="button"
              className="fw-btn w-full justify-center"
              onClick={() => {
                setReportFor({ post: actionsFor, comment: null });
                setActionsFor(null);
              }}
            >
              <Icon icon="solar:flag-bold" className="h-5 w-5" />
              {t("mcreal.report.action")}
            </button>
          )}
        </MobileSheet>
      )}

      {reportFor && (
        <MobileSheet
          title={reportFor.comment ? t("mcreal.report.comment_title") : t("mcreal.report.post_title")}
          onClose={() => setReportFor(null)}
        >
          <McRealReportForm onSubmit={sendReport} />
        </MobileSheet>
      )}

      {confirmDialog}
    </div>
  );
}
