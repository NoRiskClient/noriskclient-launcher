import { useEffect, useRef, useState } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { cn } from "../../../lib/utils";
import { shouldLoadMore } from "../../../lib/mcreal-reel";
import { MCREAL_FEEDS, MCREAL_SORTS, type McRealPost } from "../../../types/mcreal";
import { IconButton } from "../../ui/buttons/IconButton";
import { Select } from "../../ui/Select";
import { SegmentedControl } from "../../ui/SegmentedControl";
import { MENU_PANEL_CLASSES, menuItemClasses } from "../../ui/design-system";
import { MobileSheet } from "../../../mobile/MobileSheet";
import { McRealComments } from "../McRealComments";
import { McRealLightbox } from "../McRealLightbox";
import { McRealNotice } from "../McRealNotice";
import { McRealReportForm } from "../McRealReportForm";
import { McRealVotePill } from "../McRealVotePill";
import { McRealRollingNumber } from "../reel/McRealRollingNumber";
import { useMcRealFeedController } from "../useMcRealFeedController";
import { McRealDeskReel } from "./McRealDeskReel";
import "../../friends/window/friends-window.css";

const glass = "fw-pane themed-radius border-2 border-[var(--fw-line)] shadow-2xl";
const railButton = "themed-radius flex h-12 w-12 flex-col items-center justify-center fw-pane border-2 border-[var(--fw-line)] text-white transition-colors hover:bg-[var(--fw-hover)]";

export function McRealDesk({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  const feed = useMcRealFeedController();
  const { me, sort, hasMore, loading, error, refresh, reelIndex, rememberReelIndex, loadMore, chooseFeed, chooseSort, countComments, reelPosts } = feed;
  const [index, setIndex] = useState(() => Math.min(reelIndex, Math.max(reelPosts.length - 1, 0)));
  const [commentsOpen, setCommentsOpen] = useState(false);
  const [menuFor, setMenuFor] = useState<McRealPost | null>(null);
  const focused = reelPosts[index] ?? null;
  const blocking = !!(feed.openImage || feed.reportFor || feed.confirmDialog);

  useEffect(() => {
    if (index > 0 && index >= reelPosts.length) setIndex(Math.max(reelPosts.length - 1, 0));
  }, [index, reelPosts.length]);

  const listKey = `${feed.feed}:${sort}:${feed.accountId ?? ""}`;
  const shownKey = useRef(listKey);
  useEffect(() => {
    if (shownKey.current === listKey) return;
    shownKey.current = listKey;
    setIndex(0);
  }, [listKey]);

  useEffect(() => {
    rememberReelIndex(index);
    if (shouldLoadMore({ index, count: reelPosts.length, hasMore, loading })) void loadMore();
  }, [index, reelPosts.length, hasMore, loading, loadMore, rememberReelIndex]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || blocking) return;
      event.preventDefault();
      if (menuFor) setMenuFor(null);
      else if (commentsOpen) setCommentsOpen(false);
      else onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [blocking, commentsOpen, menuFor, onClose]);

  const rail = (post: McRealPost) => {
    const locked = feed.isLocked(post);
    return (
      <div className="relative flex flex-col items-center gap-2.5">
        <McRealVotePill vertical likes={post.likes} dislikes={post.dislikes} myVote={post.myVote} disabled={locked} onVote={(pressed) => feed.onVote(post, pressed)} />
        <button
          type="button"
          onClick={() => setCommentsOpen((open) => !open)}
          className={cn(railButton, commentsOpen && "bg-[color-mix(in_srgb,var(--fw-accent)_45%,transparent)]")}
          aria-label={t("mcreal.comments.title")}
          aria-pressed={commentsOpen}
        >
          <Icon icon="solar:chat-round-dots-bold" className="h-6 w-6" />
          <McRealRollingNumber value={post.commentCount} className="fw-meta" />
        </button>
        <button type="button" onClick={() => setMenuFor(menuFor ? null : post)} className={railButton} aria-label={t("mcreal.post.more")}>
          <Icon icon="solar:menu-dots-bold" className="h-6 w-6" />
        </button>
        {menuFor?.id === post.id && (
          <div className={cn(MENU_PANEL_CLASSES, "absolute bottom-0 right-full z-10 mr-2 min-w-[180px]")}>
            {feed.isOwn(post) ? (
              <button type="button" className={cn(menuItemClasses(true), "text-red-400")} onClick={() => void feed.confirmDeletePost(post).then(() => setMenuFor(null))}>
                <Icon icon="solar:trash-bin-trash-bold" className="h-4 w-4" />
                {t("mcreal.post.delete")}
              </button>
            ) : (
              <button
                type="button"
                className={menuItemClasses(true)}
                onClick={() => {
                  feed.setReportFor({ post, comment: null });
                  setMenuFor(null);
                }}
              >
                <Icon icon="solar:flag-bold" className="h-4 w-4" />
                {t("mcreal.report.action")}
              </button>
            )}
          </div>
        )}
      </div>
    );
  };

  const notice = me?.punishment ? (
    <McRealNotice icon="solar:forbidden-circle-bold" title={t("mcreal.punished.title")} body={me.punishment.reason} />
  ) : error && !loading && reelPosts.length === 0 ? (
    <div className="flex flex-col items-center gap-2 text-center">
      <p className="fw-name-lg text-white">{t("mcreal.error.title")}</p>
      <p className="fw-meta text-white/60">{t("mcreal.error.body")}</p>
      <button type="button" className="fw-btn fw-btn-ghost mt-2" onClick={() => void refresh()}>
        {t("common.try_again")}
      </button>
    </div>
  ) : !loading && reelPosts.length === 0 ? (
    <div className="flex flex-col items-center gap-1 text-center">
      <p className="fw-name-lg text-white">{t("mcreal.empty.title")}</p>
      <p className="fw-meta text-white/60">{t("mcreal.empty.body")}</p>
    </div>
  ) : null;

  return (
    <div className="fw-root flex h-full max-h-[860px] w-full max-w-[1320px] flex-col gap-3 !border-0 !bg-transparent !bg-none p-3" onClick={(event) => event.stopPropagation()}>
      <header className={cn(glass, "flex shrink-0 items-center gap-3 py-2 pl-4 pr-2")}>
        <span className="flex items-center gap-2">
          <Icon icon="solar:camera-bold" className="fw-accent h-6 w-6" />
          <span className="fw-name-lg text-white">McReal</span>
        </span>
        <div className="h-6 w-px bg-white/10" />
        <SegmentedControl
          value={feed.feed}
          onChange={(option) => void chooseFeed(option)}
          options={MCREAL_FEEDS.map((option) => ({ value: option, label: t(`mcreal.feed.${option}`) }))}
          ariaLabel="McReal"
        />
        <div className="flex-1" />
        {!!me?.streakDays && (
          <span className="flex items-center gap-1 rounded-full bg-amber-400/10 px-2.5 py-1 text-amber-400">
            <Icon icon="solar:fire-bold" className="h-4 w-4" />
            <span className="fw-name fw-num">{me.streakDays}</span>
          </span>
        )}
        <Select
          value={sort}
          onChange={(value) => void chooseSort(value as typeof sort)}
          options={MCREAL_SORTS.map((option) => ({ value: option, label: t(`mcreal.sort.${option}`) }))}
          variant="flat"
          size="sm"
          className="w-44"
          aria-label={t("mcreal.sort.label")}
        />
        <div className="h-6 w-px bg-white/10" />
        <IconButton
          variant="ghost"
          size="sm"
          icon={<Icon icon="solar:close-circle-bold" className="h-6 w-6" />}
          onClick={onClose}
          aria-label={t("common.close")}
          title={`${t("common.close")} (Esc)`}
        />
      </header>

      {me && !feed.unlocked && !me.punishment && (
        <McRealNotice icon="solar:lock-keyhole-bold" title={t("mcreal.locked.title")} body={t("mcreal.locked.body")} />
      )}

      <div className="flex min-h-[420px] min-w-0 flex-1 gap-3 overflow-hidden">
        {loading && reelPosts.length === 0 && !notice ? (
          <div className="flex flex-1 items-start justify-center">
            <div className="themed-radius aspect-video w-full max-w-[960px] animate-pulse bg-white/5" />
          </div>
        ) : notice ? (
          <div className="flex flex-1 items-center justify-center">
            <div className={cn(glass, "max-w-[420px] p-6")}>{notice}</div>
          </div>
        ) : (
          <McRealDeskReel
            posts={reelPosts}
            index={index}
            onIndexChange={setIndex}
            isOwn={feed.isOwn}
            locked={feed.isLocked}
            onLike={feed.onLike}
            onOpenImage={feed.onOpenImage}
            rail={rail}
          />
        )}

        <aside
          className={cn(
            glass,
            "flex flex-col overflow-hidden transition-[width,opacity,margin] duration-300 ease-out",
            commentsOpen && focused ? "w-[340px] opacity-100" : "-ml-3 w-0 border-0 opacity-0",
          )}
        >
          {commentsOpen && focused && (
            <div className="flex h-full w-[340px] flex-col p-4">
              <div className="mb-3 flex items-center gap-2 border-b border-white/10 pb-3">
                <h2 className="fw-name-lg text-white">{t("mcreal.comments.title")}</h2>
                <span className="rounded-full bg-white/10 px-2 py-0.5">
                  <McRealRollingNumber value={focused.commentCount} className="fw-meta text-white/70" />
                </span>
                <div className="flex-1" />
                <button type="button" onClick={() => setCommentsOpen(false)} className="text-white/60 hover:text-white" aria-label={t("common.close")}>
                  <Icon icon="solar:close-circle-bold" className="h-6 w-6" />
                </button>
              </div>
              <div className="min-h-0 flex-1">
                <McRealComments
                  key={focused.id}
                  postId={focused.id}
                  locked={feed.isLocked(focused)}
                  me={feed.accountId}
                  onCountChange={(delta) => countComments(focused.id, delta)}
                  confirmDelete={() => feed.confirmDelete("comments")}
                  onFailure={feed.failed}
                  onReport={(comment) => feed.setReportFor({ post: focused, comment })}
                />
              </div>
            </div>
          )}
        </aside>
      </div>

      {feed.openImage && (
        <McRealLightbox
          post={feed.openImage.post}
          slot={feed.openImage.slot}
          onClose={() => feed.setOpenImage(null)}
          onLike={feed.onLike}
          onToggleLike={(post) => feed.onVote(post, "up")}
        />
      )}

      {feed.reportFor && (
        <MobileSheet title={feed.reportFor.comment ? t("mcreal.report.comment_title") : t("mcreal.report.post_title")} onClose={() => feed.setReportFor(null)}>
          <McRealReportForm onSubmit={feed.sendReport} />
        </MobileSheet>
      )}

      {feed.confirmDialog}
    </div>
  );
}
