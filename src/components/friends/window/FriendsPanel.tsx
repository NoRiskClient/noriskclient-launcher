import { forwardRef, useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { useFriendsStore } from "../../../store/friends-store";
import { useChatStore } from "../../../store/chat-store";
import { useAccountScope } from "../../../hooks/useAccountScope";
import { accountScope } from "../../../lib/account-scope";
import { CountBadge } from "./CountBadge";
import { FriendsListPane } from "./FriendsListPane";
import { FriendsUnavailable } from "./FriendsUnavailable";
import { ChatView } from "./chat/ChatView";
import { RequestsView } from "./RequestsView";
import { FriendsRail } from "./rail/FriendsRail";
import "./friends-window.css";

const LIST_POLL_MS = 30_000;
const RECONNECT_MS = 5_000;
const MIN_REFRESH_GAP_MS = 3_000;

interface RefreshOptions {
  force?: boolean;
  manual?: boolean;
}

export function useFriendsRefresh({ friendsOnly = false }: { friendsOnly?: boolean } = {}) {
  const [refreshing, setRefreshing] = useState(false);
  const lastRefreshAt = useRef(0);
  const inFlight = useRef<Promise<void> | null>(null);
  const offline = useFriendsStore((s) => s.offline);
  const scope = useAccountScope();

  const refreshAll = useCallback(
    async ({ force = true, manual = false }: RefreshOptions = {}) => {
      const now = Date.now();
      if (!manual && now - lastRefreshAt.current < MIN_REFRESH_GAP_MS) return;
      lastRefreshAt.current = now;
      const friends = useFriendsStore.getState();
      const load = async () => {
        void friends.showStored();
        await friends.loadCurrentUser();
        await Promise.all(
          friendsOnly
            ? [friends.loadFriends(force)]
            : [friends.loadFriends(force), friends.loadPendingRequests(), useChatStore.getState().loadChats()],
        );
      };
      if (manual) setRefreshing(true);
      const isCurrent = accountScope.guard();
      inFlight.current ??= load().finally(() => isCurrent() && (inFlight.current = null));
      await inFlight.current;
      if (manual) setRefreshing(false);
    },
    [friendsOnly],
  );

  useEffect(() => {
    inFlight.current = null;
    lastRefreshAt.current = 0;
    void refreshAll();
  }, [refreshAll, scope]);

  useEffect(() => {
    const id = window.setInterval(
      () => {
        if (document.visibilityState === "visible") void refreshAll();
      },
      offline ? RECONNECT_MS : LIST_POLL_MS,
    );
    return () => window.clearInterval(id);
  }, [refreshAll, offline]);

  useEffect(() => {
    const onNetwork = () => void refreshAll();
    const onVisible = () => {
      if (document.visibilityState === "visible") void refreshAll({ force: false });
    };
    document.addEventListener("visibilitychange", onVisible);
    window.addEventListener("online", onNetwork);
    window.addEventListener("offline", onNetwork);
    return () => {
      window.removeEventListener("online", onNetwork);
      window.removeEventListener("offline", onNetwork);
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
