import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { useFriendsStore, type FriendsFriendUser } from "../../../../store/friends-store";
import { ChatHeader } from "./ChatHeader";
import { Composer } from "./Composer";
import { TypingLine } from "./TypingLine";
import { ConversationStart, MessageRow, MessagesSkeleton } from "./MessageRow";
import { useDelayedTrue } from "../../../../hooks/useDelayedTrue";
import { buildMessageRows } from "./message-rows";
import { useChatMessages } from "./useChatMessages";
import { useMessageActions } from "./useMessageActions";
import { isMobile } from "../../../../lib/platform";
import { cn } from "../../../../lib/utils";
import { createTypingPulse } from "../../../../lib/typing";
import { sendTyping } from "../../../../services/chat-service";
import { prefetchPlayerProfile } from "../profile/profile-prefetch";
import { FriendProfileOverlay } from "../profile/FriendProfileOverlay";
import { FriendProfilePage } from "../profile/FriendProfilePage";
import { MobileStack } from "../../../../mobile/MobileStack";
import { CallStrip } from "../../../voice/CallStrip";
import { ShareStage } from "../../../voice/ShareStage";

const NEAR_BOTTOM_PX = 120;
const SKELETON_DELAY_MS = 300;
const JUMP_FLASH_MS = 1200;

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

  const chatMessages = useChatMessages(friend.uuid, {
    beforeOlder: () => {
      const el = scrollRef.current;
      if (el) restoreFromBottom.current = el.scrollHeight - el.scrollTop;
    },
    beforeChange: () => {
      stickToBottom.current = isNearBottom();
    },
    afterSend: () => {
      stickToBottom.current = true;
    },
  });
  const { shownMessages, waiting, offline, chat, loading, loadError, reload, loadingMore, hasMore, olderFailed, loadMore, retryOlder, send, capabilities } =
    chatMessages;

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
  }, [shownMessages, loading, hasMore, loadingMore, olderFailed, scrollToBottom]);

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

  const findRow = useCallback(
    (messageId: string) =>
      scrollRef.current?.querySelector<HTMLElement>(`[data-message-id="${CSS.escape(messageId)}"]`) ?? null,
    [],
  );

  const jumpTo = useCallback(
    (messageId: string) => {
      const row = findRow(messageId);
      const calm = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
      row?.scrollIntoView({ block: "center", behavior: calm ? "auto" : "smooth" });
      const line = row?.closest(".fw-bubble-row") ?? row;
      line?.animate({ backgroundColor: ["var(--fw-highlight)", "transparent"] }, { duration: JUMP_FLASH_MS, easing: "ease-in" });
    },
    [findRow],
  );

  const actions = useMessageActions(friend, chatMessages, findRow);

  const typingChat = capabilities.actions ? chat?.id : undefined;
  const typingPulse = useMemo(
    () => createTypingPulse(() => typingChat && void sendTyping(typingChat).catch(() => {})),
    [typingChat],
  );

  const onSend = (content: string, images: File[]) => {
    send(content, images, actions.replying);
    typingPulse.reset();
    actions.cancelReply();
  };

  const onRetryLoad = () => {
    stickToBottom.current = true;
    reload();
  };

  const rows = useMemo(
    () => buildMessageRows(shownMessages, currentUserUuid, capabilities.actions),
    [shownMessages, currentUserUuid, capabilities.actions],
  );
  const deliveries = useMemo(() => new Map(waiting.map((m) => [m.id, m])), [waiting]);
  const targetId = (actions.editing ?? actions.replying)?.id;

  const typingLine = <TypingLine chatId={chat?.id} friendUuid={friend.uuid} friendName={friend.username} />;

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
              <p className="fw-name fw-muted">{t(offline ? "chat.not_stored" : "chat.load_failed")}</p>
              {!offline && <p className="fw-meta fw-faint mt-1 line-clamp-3 [overflow-wrap:anywhere]">{loadError}</p>}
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
                  key={row.message.id}
                  message={row.message}
                  delivery={deliveries.get(row.message.id)?.delivery}
                  reason={deliveries.get(row.message.id)?.reason}
                  original={row.original}
                  ts={row.ts}
                  newDay={row.newDay}
                  first={row.first}
                  last={row.last}
                  own={row.own}
                  targeted={row.message.id === targetId}
                  me={currentUserUuid}
                  friendUuid={friend.uuid}
                  friendName={friend.username}
                  backendActions={capabilities.actions}
                  onOpenProfile={openProfile}
                  onAction={actions.onAction}
                  onMenu={actions.onMenu}
                  onReact={actions.onReact}
                  onJump={jumpTo}
                />
              ))}
            </div>
          )}
        </div>

        {isMobile && typingLine}
        <Composer
          friendName={friend.username}
          disabled={!chat || !currentUserUuid}
          imagesEnabled={capabilities.images}
          replying={actions.replying}
          editing={actions.editing}
          onTyping={typingPulse.typed}
          onSend={onSend}
          onSaveEdit={actions.saveEdit}
          onEditLast={actions.editLast}
          onCancelReply={actions.cancelReply}
          onCancelEdit={actions.cancelEdit}
        />
        {!isMobile && typingLine}
      </div>
      {profileOpen && !isMobile && <FriendProfileOverlay friend={friend} onClose={closeProfile} />}
      {actions.overlays}
    </section>
  );

  if (!isMobile) return conversation;
  return (
    <MobileStack open={profileOpen} base={conversation} onClose={closeProfile}>
      <FriendProfilePage friend={friend} onBack={closeProfile} />
    </MobileStack>
  );
}
