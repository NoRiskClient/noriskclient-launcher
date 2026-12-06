import { forwardRef, useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { useFriendsStore } from "../../../store/friends-store";
import { useChatStore } from "../../../store/chat-store";
import { CountBadge } from "./CountBadge";
import { FriendsListPane } from "./FriendsListPane";
import { ChatView } from "./chat/ChatView";
import { RequestsView } from "./RequestsView";
import { FriendsRail } from "./rail/FriendsRail";
import "./friends-window.css";

const LIST_POLL_MS = 30_000;
const MIN_REFRESH_GAP_MS = 3_000;

interface RefreshOptions {
  force?: boolean;
  manual?: boolean;
}

export function useFriendsRefresh({ friendsOnly = false }: { friendsOnly?: boolean } = {}) {
  const [refreshing, setRefreshing] = useState(false);
  const lastRefreshAt = useRef(0);

  const refreshAll = useCallback(
    async ({ force = true, manual = false }: RefreshOptions = {}) => {
      const now = Date.now();
      if (!manual && now - lastRefreshAt.current < MIN_REFRESH_GAP_MS) return;
      lastRefreshAt.current = now;
      const friends = useFriendsStore.getState();
      if (manual) setRefreshing(true);
      try {
        await friends.loadCurrentUser();
        await Promise.all(
          friendsOnly
            ? [friends.loadFriends(force)]
            : [friends.loadFriends(force), friends.loadPendingRequests(), useChatStore.getState().loadChats()],
        );
      } finally {
        if (manual) setRefreshing(false);
      }
    },
    [friendsOnly],
  );

  useEffect(() => {
    void refreshAll();
    const id = window.setInterval(() => {
      if (document.visibilityState === "visible") void refreshAll();
    }, LIST_POLL_MS);
    const onVisible = () => {
      if (document.visibilityState === "visible") void refreshAll({ force: false });
    };
    document.addEventListener("visibilitychange", onVisible);
    return () => {
      window.clearInterval(id);
      document.removeEventListener("visibilitychange", onVisible);
    };
  }, [refreshAll]);

  return { refreshAll, refreshing };
}

export function useFriendRequests() {
  const pendingRequests = useFriendsStore((s) => s.pendingRequests);
  const me = useFriendsStore((s) => s.currentUser?.uuid?.toLowerCase());
  return useMemo(
    () => ({
      incoming: pendingRequests.filter((r) => r.receiver?.toLowerCase() === me),
      outgoing: pendingRequests.filter((r) => r.sender?.toLowerCase() === me),
    }),
    [pendingRequests, me],
  );
}

export function useFriendsUnavailableReason(refreshing: boolean): string | null {
  const currentUser = useFriendsStore((s) => s.currentUser);
  const error = useFriendsStore((s) => s.error);
  return !currentUser && !!error && !refreshing ? error : null;
}

export function FriendsDetail({ fallback, withRail = false }: { fallback: ReactNode; withRail?: boolean }) {
  const activeView = useFriendsStore((s) => s.activeView);
  const activeChatFriend = useFriendsStore((s) => s.activeChatFriend);
  const { incoming, outgoing } = useFriendRequests();

  if (activeView === "chat" && activeChatFriend) return <ChatView key={activeChatFriend.uuid} friend={activeChatFriend} withRail={withRail} />;
  if (activeView === "requests") return <RequestsView incoming={incoming} outgoing={outgoing} />;
  return <>{fallback}</>;
}

interface FriendsPanelProps {
  refreshing: boolean;
  onRetry: () => void;
  showRail?: boolean;
}

export const FriendsPanel = forwardRef<HTMLInputElement, FriendsPanelProps>(function FriendsPanel(
  { refreshing, onRetry, showRail = false },
  searchRef,
) {
  const activeView = useFriendsStore((s) => s.activeView);
  const activeChatFriend = useFriendsStore((s) => s.activeChatFriend);
  const hasLoadedFriends = useFriendsStore((s) => s.hasLoadedFriends);
  const unavailableReason = useFriendsUnavailableReason(refreshing);
  const { incoming } = useFriendRequests();
  const rail = showRail && activeView === "chat" ? activeChatFriend : null;

  if (unavailableReason) return <FriendsUnavailable message={unavailableReason} onRetry={onRetry} />;

  return (
    <div className="relative z-10 flex min-h-0 flex-1">
      <FriendsListPane ref={searchRef} incomingCount={incoming.length} className={activeView ? "hidden" : "flex"} />
      <main className={`min-w-0 flex-1 md:flex ${activeView ? "flex" : "hidden"}`}>
        <FriendsDetail fallback={<Welcome incomingCount={incoming.length} ready={hasLoadedFriends} />} withRail={!!rail} />
      </main>
      {rail && <FriendsRail friend={rail} />}
    </div>
  );
});

function Welcome({ incomingCount, ready }: { incomingCount: number; ready: boolean }) {
  const { t } = useTranslation();
  const openView = useFriendsStore((s) => s.openView);

  return (
    <div className="m-auto flex max-w-sm flex-col items-center px-6 text-center">
      <p className="fw-name-lg fw-muted">{t("friends.welcome_title")}</p>
      <p className="fw-meta fw-faint mt-1.5">{t("friends.welcome_body")}</p>
      {ready && incomingCount > 0 && (
        <button type="button" className="fw-btn fw-btn-ghost mt-5" onClick={() => openView("requests")}>
          <Icon icon="solar:inbox-bold" className="h-3.5 w-3.5" />
          {t("friends.view_requests")}
          <CountBadge count={incomingCount} />
        </button>
      )}
    </div>
  );
}

export function FriendsUnavailable({ message, onRetry }: { message: string | null; onRetry: () => void }) {
  const { t } = useTranslation();
  return (
    <div className="relative z-10 m-auto flex max-w-sm flex-col items-center px-6 text-center">
      <span className="fw-icon-tile mb-4">
        <Icon icon="solar:cloud-cross-bold" className="h-6 w-6" />
      </span>
      <p className="fw-name-lg fw-ink">{t("friends.unavailable_title")}</p>
      <p className="fw-meta fw-faint mt-1.5">{t("friends.unavailable_body")}</p>
      {message && <p className="fw-meta fw-faint mt-3 break-words opacity-70">{message}</p>}
      <button type="button" className="fw-btn fw-btn-ghost mt-5" onClick={onRetry}>
        {t("common.try_again")}
      </button>
    </div>
  );
}
