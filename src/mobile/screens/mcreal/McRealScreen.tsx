import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { canSeeOthers, useMcRealStore } from "../../../store/mcreal-store";
import { useMinecraftAuthStore } from "../../../store/minecraft-auth-store";
import { useThemeStore } from "../../../store/useThemeStore";
import { isLivePost } from "../../../lib/mcreal";
import { withAlpha } from "../../../lib/color";
import { MCREAL_FEEDS, MCREAL_SORTS, type McRealComment, type McRealImageSlot, type McRealPost, type McRealReportReason } from "../../../types/mcreal";
import { McRealPostCard } from "../../../components/mcreal/McRealPostCard";
import { McRealLightbox } from "../../../components/mcreal/McRealLightbox";
import { McRealComments } from "../../../components/mcreal/McRealComments";
import { McRealNotice } from "../../../components/mcreal/McRealNotice";
import { McRealReportForm } from "../../../components/mcreal/McRealReportForm";
import { toast } from "../../../components/ui/GlobalToaster";
import { useConfirmDialog } from "../../../hooks/useConfirmDialog";
import { useMcRealFeedback } from "../../../components/mcreal/useMcRealFeedback";
import { reportMcReal } from "../../../services/mcreal-service";
import { MobileSheet } from "../../MobileSheet";
import { MOBILE_TAB_BAR_SPACE } from "../../MobileTabBar";
import { glassSurface } from "../../glass";
import "../../../components/friends/window/friends-window.css";

export function McRealScreen() {
  const { t } = useTranslation();
  const accent = useThemeStore((s) => s.accentColor.value);
  const accountId = useMinecraftAuthStore((s) => s.activeAccount?.id);
  const { me, feed, sort, posts, hasMore, loading, error, refresh, loadMore, chooseFeed, chooseSort, votePost, deletePost, countComments } =
    useMcRealStore();
  const [openImage, setOpenImage] = useState<{ post: McRealPost; slot: McRealImageSlot } | null>(null);
  const [commentsFor, setCommentsFor] = useState<McRealPost | null>(null);
  const [actionsFor, setActionsFor] = useState<McRealPost | null>(null);
  const [reportFor, setReportFor] = useState<{ post: McRealPost; comment: McRealComment | null } | null>(null);
  const { confirm, confirmDialog } = useConfirmDialog();
  const { failed, confirmDelete } = useMcRealFeedback(confirm);
  const scrollerRef = useRef<HTMLDivElement>(null);
  const sentinelRef = useRef<HTMLDivElement>(null);
  const unlocked = canSeeOthers(me);
  const ownPosts = useMemo(() => (me?.todaysPosts ?? []).filter(isLivePost), [me]);

  useEffect(() => {
    void refresh();
    const onVisible = () => document.visibilityState === "visible" && void refresh();
    document.addEventListener("visibilitychange", onVisible);
    return () => document.removeEventListener("visibilitychange", onVisible);
  }, [refresh, accountId]);

  useEffect(() => {
    const sentinel = sentinelRef.current;
    const root = scrollerRef.current;
    if (!sentinel || !root) return;
    const observer = new IntersectionObserver((entries) => entries[0]?.isIntersecting && void loadMore(), {
      root,
      rootMargin: "600px 0px",
    });
    observer.observe(sentinel);
    return () => observer.disconnect();
  }, [loadMore, posts.length]);

  const isOwn = useCallback((post: McRealPost) => ownPosts.some((own) => own.id === post.id), [ownPosts]);
  const onVote = useCallback((post: McRealPost, pressed: "up" | "down") => void votePost(post.id, pressed).catch(failed), [votePost, failed]);
  const onLike = useCallback(
    (post: McRealPost) => post.myVote !== true && void votePost(post.id, "up").catch(failed),
    [votePost, failed],
  );
  const onOpenImage = useCallback((post: McRealPost, slot: McRealImageSlot) => setOpenImage({ post, slot }), []);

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

  const showEmpty = !loading && !error && posts.length === 0 && ownPosts.length === 0;

  return (
    <div
      ref={scrollerRef}
      className="fw-root h-full overflow-y-auto overflow-x-hidden overscroll-contain !border-0 !bg-transparent !bg-none pt-[env(safe-area-inset-top)]"
      style={{ paddingBottom: MOBILE_TAB_BAR_SPACE }}
    >
      <header className="flex items-center gap-3 px-4 pb-3 pt-3">
        <h1 className="fw-title min-w-0 flex-1 text-3xl">McReal</h1>
        {!!me?.streakDays && (
          <span className="fw-name flex items-center gap-1 text-amber-400">
            <Icon icon="solar:fire-bold" className="h-5 w-5" />
            <span className="fw-num">{me.streakDays}</span>
          </span>
        )}
      </header>

      <div className="flex items-center gap-2 px-4 pb-3">
        <div className="themed-radius flex flex-1 gap-1 p-1" style={glassSurface(accent)}>
          {MCREAL_FEEDS.map((option) => (
            <button
              key={option}
              type="button"
              onClick={() => void chooseFeed(option)}
              className="themed-radius fw-name flex-1 py-1.5 text-center"
              style={option === feed ? { backgroundColor: withAlpha(accent, 0.35), color: "#fff" } : { color: "var(--fw-ink-muted)" }}
            >
              {t(`mcreal.feed.${option}`)}
            </button>
          ))}
        </div>
        <label className="themed-radius relative flex h-[38px] w-[38px] items-center justify-center" style={glassSurface(accent)}>
          <Icon icon="solar:sort-vertical-bold" className="fw-muted h-5 w-5" />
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

      {me?.punishment && (
        <div className="mx-4 mb-4">
          <McRealNotice icon="solar:forbidden-circle-bold" title={t("mcreal.punished.title")} body={me.punishment.reason} />
        </div>
      )}
      {me && !unlocked && !me.punishment && (
        <div className="mx-4 mb-4">
          <McRealNotice icon="solar:lock-keyhole-bold" title={t("mcreal.locked.title")} body={t("mcreal.locked.body")} />
        </div>
      )}

      <div className="space-y-7 px-4">
        {ownPosts.map((post) => (
          <McRealPostCard
            key={post.id}
            post={post}
            isOwn
            locked={false}
            onOpenImage={onOpenImage}
            onVote={onVote}
            onLike={onLike}
            onOpenComments={setCommentsFor}
            onMore={setActionsFor}
          />
        ))}
        {posts.map((post) => (
          <McRealPostCard
            key={post.id}
            post={post}
            isOwn={false}
            locked={!unlocked}
            onOpenImage={onOpenImage}
            onVote={onVote}
            onLike={onLike}
            onOpenComments={setCommentsFor}
            onMore={setActionsFor}
          />
        ))}
      </div>

      <div ref={sentinelRef} className="h-px" />

      {loading && <p className="fw-meta fw-faint py-6 text-center">{t("common.loading")}</p>}
      {error && !loading && (
        <div className="flex flex-col items-center gap-2 px-6 py-10 text-center">
          <p className="fw-name-lg fw-ink">{t("mcreal.error.title")}</p>
          <p className="fw-meta fw-faint">{t("mcreal.error.body")}</p>
          <button type="button" className="fw-btn fw-btn-ghost mt-2" onClick={() => void refresh()}>
            {t("common.try_again")}
          </button>
        </div>
      )}
      {showEmpty && (
        <div className="flex flex-col items-center gap-1 px-6 py-10 text-center">
          <p className="fw-name-lg fw-muted">{t("mcreal.empty.title")}</p>
          <p className="fw-meta fw-faint">{t("mcreal.empty.body")}</p>
        </div>
      )}
      {!hasMore && !loading && !error && posts.length > 0 && (
        <p className="fw-meta fw-faint py-8 text-center">{t("mcreal.end")}</p>
      )}

      {openImage && <McRealLightbox post={openImage.post} slot={openImage.slot} onClose={() => setOpenImage(null)} />}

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
