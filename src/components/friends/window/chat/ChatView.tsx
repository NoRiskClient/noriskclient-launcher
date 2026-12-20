import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type MouseEvent } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { useFriendsStore, type FriendsFriendUser } from "../../../../store/friends-store";
import { toast } from "../../../ui/GlobalToaster";
import { translateApiError } from "../../../../utils/nrc-error-translations";
import type { ChatMessage } from "../../../../store/chat-store";
import { ChatHeader } from "./ChatHeader";
import { Composer } from "./Composer";
import { ConversationStart, MessageRow, MessagesSkeleton } from "./MessageRow";
import { useDelayedTrue } from "../../../../hooks/useDelayedTrue";
import { buildMessageRows } from "./message-rows";
import { useChatMessages } from "./useChatMessages";
import { isMobile } from "../../../../lib/platform";
import { cn } from "../../../../lib/utils";
import { prefetchPlayerProfile } from "../profile/profile-prefetch";
import { FriendProfileOverlay } from "../profile/FriendProfileOverlay";
import { FriendProfilePage } from "../profile/FriendProfilePage";
import { MobileStack } from "../../../../mobile/MobileStack";
import { useReportFlow } from "../../../moderation/useReportFlow";
import { useActionMenu, type ActionMenuItem } from "../../../ui/useActionMenu";
import { useFriendActions } from "../useFriendActions";
import { sameUuid } from "../../../../lib/uuid";
import { CallStrip } from "../../../voice/CallStrip";
import { ShareStage } from "../../../voice/ShareStage";

const NEAR_BOTTOM_PX = 120;
const SKELETON_DELAY_MS = 300;

export function ChatView({ friend, withRail = false }: { friend: FriendsFriendUser; withRail?: boolean }) {
  const { t } = useTranslation();
  const currentUserUuid = useFriendsStore((s) => s.currentUser?.uuid);
  const [profileOpen, setProfileOpen] = useState(false);
  const closeProfile = useCallback(() => setProfileOpen(false), []);
  const openProfile = useCallback(() => setProfileOpen(true), []);

  useEffect(() => prefetchPlayerProfile(friend.uuid), [friend.uuid]);

  const scrollRef = useRef<HTMLDivElement>(null);
  const topSentinelRef = useRef<HTMLDivElement>(null);
  const restoreFromBottom = useRef<number | null>(null);
  const stickToBottom = useRef(true);

  const isNearBottom = () => {
    const el = scrollRef.current;
    if (!el) return true;
    return el.scrollHeight - el.scrollTop - el.clientHeight < NEAR_BOTTOM_PX;
  };

  const { messages, chat, loading, loadError, reload, loadingMore, hasMore, olderFailed, loadMore, retryOlder, send } =
    useChatMessages(friend.uuid, {
      beforeOlder: () => {
        const el = scrollRef.current;
        if (el) restoreFromBottom.current = el.scrollHeight - el.scrollTop;
      },
      beforeNewer: () => {
        stickToBottom.current = isNearBottom();
      },
      afterSend: () => {
        stickToBottom.current = true;
      },
    });

  const showSkeleton = useDelayedTrue(loading, SKELETON_DELAY_MS, SKELETON_DELAY_MS);

  const scrollToBottom = useCallback(() => {
    const el = scrollRef.current;
    if (el) el.scrollTo({ top: el.scrollHeight });
  }, []);

  useLayoutEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    if (restoreFromBottom.current !== null) {
      el.scrollTop = el.scrollHeight - restoreFromBottom.current;
      restoreFromBottom.current = null;
      return;
    }
    if (stickToBottom.current) scrollToBottom();
  }, [messages, loading, hasMore, loadingMore, olderFailed, scrollToBottom]);

  useEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    let atBottom = true;
    const remember = () => {
      atBottom = isNearBottom();
    };
    const observer = new ResizeObserver(() => {
      if (atBottom) el.scrollTop = el.scrollHeight;
    });
    el.addEventListener("scroll", remember, { passive: true });
    observer.observe(el);
    for (const child of Array.from(el.children)) observer.observe(child);
    return () => {
      el.removeEventListener("scroll", remember);
      observer.disconnect();
    };
  }, [loading]);

  useEffect(() => {
    const sentinel = topSentinelRef.current;
    const root = scrollRef.current;
    if (!sentinel || !root || !hasMore || loading) return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries[0]?.isIntersecting) void loadMore();
      },
      { root, rootMargin: "160px 0px 0px 0px" },
    );
    observer.observe(sentinel);
    return () => observer.disconnect();
  }, [hasMore, loading, loadMore]);

  const onSend = async (content: string): Promise<boolean> => {
    try {
      await send(content);
      return true;
    } catch (e) {
      toast.error(translateApiError(e, t("chat.send_failed")));
      return false;
    }
  };

  const onRetryLoad = () => {
    stickToBottom.current = true;
    reload();
  };

  const { report, reportSheet } = useReportFlow();
  const { copy } = useFriendActions();
  const actionMenu = useActionMenu();
  const openMessageMenu = useCallback(
    (message: ChatMessage, event?: MouseEvent) => {
      const items: ActionMenuItem[] = [
        { id: "copy", label: t("moderation.copy_text"), icon: "solar:copy-bold", onClick: () => void copy(message.content) },
      ];
      if (!sameUuid(message.senderId, currentUserUuid)) {
        items.push({
          id: "report",
          label: t("moderation.report_message_title"),
          icon: "solar:flag-bold",
          destructive: true,
          separator: true,
          onClick: () => report({ kind: "message", accused: message.senderId, name: friend.username, messageId: message._id }),
        });
      }
      actionMenu.open(t("moderation.more_options"), items, event);
    },
    [t, copy, report, actionMenu.open, friend.username, currentUserUuid],
  );

  const rows = useMemo(() => buildMessageRows(messages, currentUserUuid), [messages, currentUserUuid]);

  const conversation = (
    <section className="relative flex h-full min-h-0 min-w-0 flex-1 flex-col">
      <ChatHeader friend={friend} onOpenProfile={openProfile} />
      {!withRail && <CallStrip peer={friend.uuid} />}
      <ShareStage peer={friend.uuid} />

      <div className={cn("flex min-h-0 flex-1 flex-col", isMobile && "keyboard-lift")}>
        <div ref={scrollRef} className="fw-scroll flex min-h-0 flex-1 flex-col">
          {loading ? (
            showSkeleton && <MessagesSkeleton />
          ) : loadError ? (
            <div className="m-auto flex max-w-xs flex-col items-center px-6 text-center">
              <span className="fw-icon-tile mb-3">
                <Icon icon="solar:cloud-cross-bold" className="h-6 w-6" />
              </span>
              <p className="fw-name fw-muted">{t("chat.load_failed")}</p>
              <p className="fw-meta fw-faint mt-1 break-words">{loadError}</p>
              <button type="button" className="fw-btn fw-btn-ghost mt-4" onClick={onRetryLoad}>
                {t("common.try_again")}
              </button>
            </div>
          ) : (
            <div className="mt-auto pb-4">
              <div ref={topSentinelRef} className="h-px" />
              {loadingMore && (
                <div className="flex justify-center py-3">
                  <Icon icon="svg-spinners:ring-resize" className="fw-faint h-4 w-4" />
                </div>
              )}
              {olderFailed && (
                <div className="flex flex-col items-center gap-2 py-3">
                  <p className="fw-meta fw-faint">{t("chat.load_older_failed")}</p>
                  <button type="button" className="fw-btn fw-btn-ghost" onClick={retryOlder}>
                    {t("common.try_again")}
                  </button>
                </div>
              )}
              {!hasMore && <ConversationStart friend={friend} />}
              {rows.map((row) => (
                <MessageRow
                  key={row.message._id}
                  message={row.message}
                  ts={row.ts}
                  newDay={row.newDay}
                  first={row.first}
                  last={row.last}
                  own={row.own}
                  friendUuid={friend.uuid}
                  friendName={friend.username}
                  onOpenProfile={openProfile}
                  onMenu={openMessageMenu}
                />
              ))}
            </div>
          )}
        </div>

        <Composer friendName={friend.username} disabled={!chat} onSend={onSend} />
      </div>
      {profileOpen && !isMobile && <FriendProfileOverlay friend={friend} onClose={closeProfile} />}
      {actionMenu.element}
      {reportSheet}
    </section>
  );

  if (!isMobile) return conversation;
  return (
    <MobileStack open={profileOpen} base={conversation} onClose={closeProfile}>
      <FriendProfilePage friend={friend} onBack={closeProfile} />
    </MobileStack>
  );
}
