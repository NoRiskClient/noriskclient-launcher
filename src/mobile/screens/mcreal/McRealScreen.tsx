import { useCallback, useState } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { MCREAL_FEEDS, MCREAL_SORTS } from "../../../types/mcreal";
import { McRealReel } from "../../../components/mcreal/reel/McRealReel";
import { McRealLightbox } from "../../../components/mcreal/McRealLightbox";
import { McRealComments } from "../../../components/mcreal/McRealComments";
import { McRealNotice } from "../../../components/mcreal/McRealNotice";
import { McRealReportForm } from "../../../components/mcreal/McRealReportForm";
import { useMcRealFeedController } from "../../../components/mcreal/useMcRealFeedController";
import type { ProfileTarget } from "../../../components/friends/window/profile/PlayerProfileFor";
import { useFriendsStore } from "../../../store/friends-store";
import { MobileSheet } from "../../MobileSheet";
import { MobileStack } from "../../MobileStack";
import { MobileProfilePage } from "../../MobileProfilePage";
import { SheetAction } from "../../SheetAction";
import { MOBILE_TAB_BAR_SPACE } from "../../MobileTabBar";
import "../../../components/friends/window/friends-window.css";

export function McRealScreen({ onOpenChat }: { onOpenChat: () => void }) {
  const { t } = useTranslation();
  const [profile, setProfile] = useState<ProfileTarget | null>(null);
  const {
    me, feed, sort, hasMore, loading, error, refresh, reelIndex, rememberReelIndex, loadMore, chooseFeed, chooseSort, countComments,
    accountId, unlocked, reelPosts, isOwn, isLocked, onVote, onLike, onOpenImage, openImage, setOpenImage, commentsFor, setCommentsFor,
    actionsFor, setActionsFor, reportFor, setReportFor, confirmDeletePost, sendReport, confirmDelete, failed, confirmDialog,
  } = useMcRealFeedController();
  const onLoadMore = useCallback(() => void loadMore(), [loadMore]);

  const showEmpty = !loading && !error && reelPosts.length === 0;
  const openProfile = useCallback(
    ({ author, authorName }: { author: string; authorName?: string | null }) => {
      setCommentsFor(null);
      setProfile({ uuid: author, username: authorName ?? author.slice(0, 8) });
    },
    [setCommentsFor],
  );

  const feedPage = (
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
        onOpenProfile={openProfile}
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
            onOpenProfile={openProfile}
          />
        </MobileSheet>
      )}

      {actionsFor && (
        <MobileSheet title={t("mcreal.post.more")} onClose={() => setActionsFor(null)}>
          {isOwn(actionsFor) ? (
            <SheetAction
              icon="solar:trash-bin-trash-bold"
              label={t("mcreal.post.delete")}
              danger
              onClick={() => void confirmDeletePost(actionsFor)}
            />
          ) : (
            <SheetAction
              icon="solar:flag-bold"
              label={t("mcreal.report.action")}
              danger
              onClick={() => {
                setReportFor({ post: actionsFor, comment: null });
                setActionsFor(null);
              }}
            />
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

  return (
    <MobileStack open={!!profile} base={feedPage} onClose={() => setProfile(null)}>
      {profile && (
        <MobileProfilePage
          target={profile}
          onBack={() => setProfile(null)}
          onMessage={(friend) => {
            useFriendsStore.getState().openChat(friend);
            setProfile(null);
            onOpenChat();
          }}
        />
      )}
    </MobileStack>
  );
}
