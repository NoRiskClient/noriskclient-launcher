import { memo, useMemo, useState } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { Virtuoso } from "react-virtuoso";
import { useFriendsStore, type FriendsFriendUser } from "../../../store/friends-store";
import { messageTime, useChatStore, type ComputedChat } from "../../../store/chat-store";
import { buildPeopleSections, type SectionKey, type SectionRow } from "../../../components/friends/window/people-sections";
import { PlayerAvatar } from "../../../components/friends/window/PlayerAvatar";
import { CountBadge } from "../../../components/friends/window/CountBadge";
import { isOnlineState, statusMeta } from "../../../components/friends/window/status";
import { formatListStamp } from "../../../components/friends/window/time";
import { tapHaptic } from "../../../lib/haptics";
import { MOBILE_TAB_BAR_SPACE } from "../../MobileTabBar";

type ListItem = { kind: "header"; key: SectionKey; count: number } | { kind: "row"; key: SectionKey; row: SectionRow };

const SECTION_LABEL_KEY: Record<SectionKey, string> = {
  recent: "mobile.friends.chats",
  friends: "mobile.friends.all_friends",
};

interface MessengerHomeProps {
  incomingRequests: number;
  onAddFriend: () => void;
}

export function MessengerHome({ incomingRequests, onAddFriend }: MessengerHomeProps) {
  const { t } = useTranslation();
  const [query, setQuery] = useState("");
  const [scroller, setScroller] = useState<HTMLDivElement | null>(null);
  const openView = useFriendsStore((s) => s.openView);
  const friends = useFriendsStore((s) => s.friends);
  const isLoading = useFriendsStore((s) => s.isLoading);
  const me = useFriendsStore((s) => s.currentUser?.uuid);
  const chats = useChatStore((s) => s.chats);
  const readUpTo = useChatStore((s) => s.readUpTo);

  const sections = useMemo(
    () => buildPeopleSections({ friends, chats, readUpTo, me, query, recentLimit: Number.POSITIVE_INFINITY }),
    [friends, chats, readUpTo, me, query],
  );

  const items = useMemo<ListItem[]>(
    () =>
      sections.flatMap((section) =>
        section.rows.length === 0
          ? []
          : [
              { kind: "header" as const, key: section.key, count: section.rows.length },
              ...section.rows.map((row) => ({ kind: "row" as const, key: section.key, row })),
            ],
      ),
    [sections],
  );

  const onlineFriends = useMemo(
    () => friends.filter((f) => isOnlineState(f.state)).sort((a, b) => a.username.localeCompare(b.username)),
    [friends],
  );

  return (
    <div
      ref={setScroller}
      className="fw-scroll h-full overflow-y-auto overflow-x-hidden overscroll-contain"
      style={{ paddingBottom: MOBILE_TAB_BAR_SPACE }}
    >
      <header className="flex items-center gap-2 px-4 pb-2 pt-3">
        <h1 className="fw-title min-w-0 flex-1 truncate text-3xl">{t("mobile.friends.title")}</h1>
        <button
          type="button"
          className="fw-icon-btn relative h-10 w-10"
          onClick={() => openView("requests")}
          aria-label={t("friends.view_requests")}
        >
          <Icon icon="solar:inbox-bold" className="h-6 w-6" />
          <CountBadge count={incomingRequests} corner />
        </button>
        <button
          type="button"
          className="fw-icon-btn h-10 w-10"
          onClick={onAddFriend}
          aria-label={t("mobile.friends.add")}
        >
          <Icon icon="solar:user-plus-bold" className="h-6 w-6" />
        </button>
      </header>

      <div className="px-4 pb-3">
        <label className="fw-field flex items-center gap-2 px-3 py-2.5">
          <Icon icon="solar:magnifer-linear" className="fw-faint h-5 w-5 shrink-0" />
          <input
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={t("friends.search_placeholder")}
            className="fw-name fw-ink min-w-0 flex-1 bg-transparent text-base outline-none"
            enterKeyHint="search"
          />
          {query && (
            <button type="button" className="fw-faint" onClick={() => setQuery("")} aria-label={t("common.clear")}>
              <Icon icon="solar:close-circle-bold" className="h-5 w-5" />
            </button>
          )}
        </label>
      </div>

      {!query && onlineFriends.length > 0 && <OnlineStrip friends={onlineFriends} />}

      {isLoading && friends.length === 0 ? (
        <p className="fw-meta fw-faint px-4 py-8 text-center">{t("common.loading")}</p>
      ) : items.length === 0 ? (
        <p className="fw-meta fw-faint px-4 py-8 text-center">
          {query ? t("friends.no_search_results", { query: query.trim() }) : t("friends.no_friends_hint")}
        </p>
      ) : (
        scroller && (
          <Virtuoso
            customScrollParent={scroller}
            data={items}
            computeItemKey={(_, item) => (item.kind === "header" ? `h:${item.key}` : `${item.key}:${item.row.friend.uuid}`)}
            itemContent={(_, item) =>
              item.kind === "header" ? (
                <ListSectionTitle label={t(SECTION_LABEL_KEY[item.key])} count={item.count} />
              ) : (
                <ConversationRow friend={item.row.friend} chat={item.row.chat} unread={item.row.unread} me={me} />
              )
            }
          />
        )
      )}
    </div>
  );
}

function OnlineStrip({ friends }: { friends: FriendsFriendUser[] }) {
  const { t } = useTranslation();
  const openChat = useFriendsStore((s) => s.openChat);

  return (
    <section className="pb-2">
      <ListSectionTitle label={t("friends.online")} count={friends.length} />
      <div className="no-scrollbar flex gap-3 overflow-x-auto px-4 pb-2">
        {friends.map((friend) => (
          <button
            key={friend.uuid}
            type="button"
            className="flex w-16 shrink-0 flex-col items-center gap-1.5 bg-transparent"
            onClick={() => {
              tapHaptic();
              openChat(friend);
            }}
          >
            <PlayerAvatar uuid={friend.uuid} name={friend.username} size={52} status={friend.state} />
            <span className="fw-meta fw-muted w-full truncate text-center">{friend.username}</span>
          </button>
        ))}
      </div>
    </section>
  );
}


const ConversationRow = memo(function ConversationRow({
  friend,
  chat,
  unread,
  me,
}: {
  friend: FriendsFriendUser;
  chat?: ComputedChat;
  unread: number;
  me: string | undefined;
}) {
  const { t } = useTranslation();
  const openChat = useFriendsStore((s) => s.openChat);
  const online = isOnlineState(friend.state);
  const latest = chat?.latestMessage;
  const ownLatest = !!latest && latest.senderId.toLowerCase() === me?.toLowerCase();

  const preview = latest
    ? latest.deletedAt
      ? t("chat.message_deleted")
      : `${ownLatest ? `${t("chat.you_prefix")} ` : ""}${latest.content}`
    : online && friend.server
      ? t("friends.playing_on", { server: friend.server })
      : t(statusMeta(friend.state).labelKey);

  return (
    <button
      type="button"
      className="flex w-full items-center gap-3 bg-transparent px-4 py-2.5 text-left active:bg-white/5"
      onClick={() => openChat(friend)}
    >
      <PlayerAvatar uuid={friend.uuid} name={friend.username} size={48} status={friend.state} dim={!online && !latest} />
      <span className="fw-sep flex min-w-0 flex-1 flex-col gap-0.5 self-stretch justify-center pb-2.5">
        <span className="flex items-baseline gap-2">
          <span className={`fw-name-lg min-w-0 flex-1 truncate ${unread > 0 || online ? "fw-ink" : "fw-muted"}`}>
            {friend.username}
          </span>
          {latest && <span className="fw-meta fw-faint fw-num shrink-0">{formatListStamp(messageTime(latest), t)}</span>}
        </span>
        <span className="flex items-center gap-2">
          <span className={`fw-meta min-w-0 flex-1 truncate ${unread > 0 ? "fw-ink" : "fw-faint"}`}>{preview}</span>
          <CountBadge count={unread} />
        </span>
      </span>
    </button>
  );
});

function ListSectionTitle({ label, count }: { label: string; count?: number }) {
  return (
    <div className="flex items-baseline gap-2 px-4 pb-1.5 pt-4">
      <span className="fw-label">{label}</span>
      {count !== undefined && <span className="fw-meta fw-faint fw-num">{count}</span>}
    </div>
  );
}
