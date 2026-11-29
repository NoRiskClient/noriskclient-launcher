import { forwardRef, memo, useCallback, useMemo, useRef, useState, type MouseEvent } from "react";
import { Virtuoso } from "react-virtuoso";
import { SearchWithFilters } from "../../ui/SearchWithFilters";
import { CardContextMenu, useCardContextMenu } from "../../ui/CardContextMenu";
import type { ContextMenuItem } from "../../ui/SettingsContextMenu";
import { prefetchOnHover } from "./chat/useChatMessages";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { useFriendsStore, type FriendsFriendUser } from "../../../store/friends-store";
import { messageTime, useChatStore, type ComputedChat } from "../../../store/chat-store";
import { PlayerAvatar } from "./PlayerAvatar";
import { RemoveFriendPopover } from "./RemoveFriendPopover";
import { useFriendActions } from "./useFriendActions";
import { CountBadge } from "./CountBadge";
import { Popover } from "./Popover";
import { AddFriendForm } from "./AddFriendForm";
import { SelfBar } from "./SelfBar";
import { isOnlineState, statusMeta } from "./status";
import { formatListStamp } from "./time";
import { buildPeopleSections, type PeopleSection, type SectionKey } from "./people-sections";

interface FriendsListPaneProps {
  incomingCount: number;
}

export const FriendsListPane = forwardRef<HTMLInputElement, FriendsListPaneProps>(function FriendsListPane(
  { incomingCount },
  searchRef,
) {
  const { t } = useTranslation();
  const activeView = useFriendsStore((s) => s.activeView);
  const openView = useFriendsStore((s) => s.openView);
  const [query, setQuery] = useState("");
  const [addOpen, setAddOpen] = useState(false);
  const [scroller, setScroller] = useState<HTMLDivElement | null>(null);
  const addRef = useRef<HTMLButtonElement>(null);

  return (
    <aside className="fw-pane fw-line-r flex w-[300px] shrink-0 flex-col">
      <div className="p-3">
        <div className="flex items-center gap-1.5">
          <SearchWithFilters
            inputRef={searchRef}
            placeholder={t("friends.search_placeholder")}
            searchValue={query}
            onSearchChange={setQuery}
            showSort={false}
            showFilter={false}
            compact
            className="min-w-0 flex-1"
          />
          <button
            type="button"
            className="fw-icon-btn"
            data-active={activeView === "requests"}
            onClick={() => openView("requests")}
            title={t("friends.requests_title")}
            aria-label={t("friends.requests_title")}
          >
            <Icon icon="solar:inbox-bold" className="h-4 w-4" />
            <CountBadge count={incomingCount} max={9} corner />
          </button>
          <button
            ref={addRef}
            type="button"
            className="fw-icon-btn"
            data-active={addOpen}
            onClick={() => setAddOpen((v) => !v)}
            title={t("friends.add_friend")}
            aria-label={t("friends.add_friend")}
          >
            <Icon icon="solar:user-plus-bold" className="h-4 w-4" />
          </button>
          <Popover open={addOpen} onClose={() => setAddOpen(false)} anchorRef={addRef} width={300} align="end">
            <div className="p-2">
              <div className="fw-label mb-2">{t("friends.add_friend")}</div>
              <AddFriendForm autoFocus />
            </div>
          </Popover>
        </div>
      </div>

      <div ref={setScroller} className="fw-scroll min-h-0 flex-1 px-2 pb-2">
        {scroller && <PeopleList query={query} scroller={scroller} />}
      </div>

      <SelfBar />
    </aside>
  );
});

const SECTION_META: Record<SectionKey, { labelKey: string; icon: string }> = {
  recent: { labelKey: "friends.section_recent", icon: "solar:chat-line-bold" },
  friends: { labelKey: "friends.section_friends", icon: "solar:users-group-rounded-bold" },
};

type ListItem =
  | { kind: "header"; section: PeopleSection }
  | { kind: "row"; section: SectionKey; row: PeopleSection["rows"][number] };

function PeopleList({ query, scroller }: { query: string; scroller: HTMLElement }) {
  const { t } = useTranslation();
  const friends = useFriendsStore((s) => s.friends);
  const isLoading = useFriendsStore((s) => s.isLoading);
  const currentUserUuid = useFriendsStore((s) => s.currentUser?.uuid);
  const chats = useChatStore((s) => s.chats);
  const readUpTo = useChatStore((s) => s.readUpTo);
  const [collapsed, setCollapsed] = useState<Partial<Record<SectionKey, boolean>>>({});
  const menu = useFriendMenu();

  const sections = useMemo(
    () => buildPeopleSections({ friends, chats, readUpTo, me: currentUserUuid, query }),
    [friends, chats, readUpTo, currentUserUuid, query],
  );

  const items = useMemo<ListItem[]>(
    () =>
      sections.flatMap((section) =>
        section.rows.length === 0
          ? []
          : [
              { kind: "header" as const, section },
              ...(collapsed[section.key]
                ? []
                : section.rows.map((row) => ({ kind: "row" as const, section: section.key, row }))),
            ],
      ),
    [sections, collapsed],
  );

  if (isLoading) return <ListSkeleton />;

  if (friends.length === 0) {
    return (
      <ListEmpty
        icon="solar:users-group-rounded-bold"
        title={t("friends.no_friends_title")}
        body={t("friends.no_friends_hint")}
      />
    );
  }

  if (sections.every((s) => s.rows.length === 0)) {
    return <ListEmpty icon="solar:magnifer-bold" title={t("friends.no_search_results", { query: query.trim() })} />;
  }

  return (
    <>
      <Virtuoso
        customScrollParent={scroller}
        data={items}
        computeItemKey={(_, item) => (item.kind === "header" ? `h:${item.section.key}` : `${item.section}:${item.row.friend.uuid}`)}
        itemContent={(_, item) =>
          item.kind === "header" ? (
            <SectionHeader
              section={item.section}
              collapsed={!!collapsed[item.section.key]}
              onToggle={() => setCollapsed((c) => ({ ...c, [item.section.key]: !c[item.section.key] }))}
            />
          ) : item.section === "recent" && item.row.chat ? (
            <div className="pb-px">
              <ChatRow chat={item.row.chat} friend={item.row.friend} unread={item.row.unread} onMenu={menu.open} />
            </div>
          ) : (
            <div className="pb-px">
              <FriendRow friend={item.row.friend} unread={item.row.unread} onMenu={menu.open} />
            </div>
          )
        }
      />
      {menu.element}
    </>
  );
}

type OpenFriendMenu = (friend: FriendsFriendUser, event: MouseEvent<HTMLElement>) => void;

function useFriendMenu() {
  const { t } = useTranslation();
  const openChat = useFriendsStore((s) => s.openChat);
  const { busy, togglePing, remove, copy } = useFriendActions();
  const { menu, open: openMenu, close } = useCardContextMenu<FriendsFriendUser>();
  const anchorRef = useRef<HTMLElement | null>(null);
  const [confirming, setConfirming] = useState<FriendsFriendUser | null>(null);

  const open = useCallback<OpenFriendMenu>(
    (friend, event) => {
      anchorRef.current = event.currentTarget;
      openMenu(friend, event);
    },
    [openMenu],
  );

  const friend = menu?.target;
  const server = friend && isOnlineState(friend.state) ? friend.server : null;
  const items: ContextMenuItem<FriendsFriendUser>[] = friend
    ? [
        { id: "chat", label: t("friends.menu.open_chat"), icon: "solar:chat-line-bold", onClick: openChat },
        {
          id: "ping",
          label: t(friend.pingEnabled ? "friends.ping_disable" : "friends.ping_enable"),
          icon: friend.pingEnabled ? "solar:bell-linear" : "solar:bell-bing-bold",
          disabled: busy,
          onClick: togglePing,
        },
        ...(server
          ? [{ id: "server", label: t("friends.menu.copy_server"), icon: "solar:server-bold", separator: true, onClick: () => copy(server) }]
          : []),
        { id: "name", label: t("friends.menu.copy_name"), icon: "solar:copy-bold", separator: !server, onClick: (f) => copy(f.username) },
        { id: "uuid", label: t("friends.menu.copy_uuid"), icon: "solar:hashtag-bold", onClick: (f) => copy(f.uuid) },
        {
          id: "remove",
          label: t("friends.remove_friend"),
          icon: "solar:user-minus-bold",
          destructive: true,
          separator: true,
          onClick: setConfirming,
        },
      ]
    : [];

  const element = (
    <>
      <CardContextMenu menu={menu} items={items} onClose={close} />
      <RemoveFriendPopover
        friend={confirming}
        anchorRef={anchorRef}
        removing={busy}
        onConfirm={(f) => remove(f).then(() => setConfirming(null))}
        onClose={() => setConfirming(null)}
      />
    </>
  );

  return { open, element };
}

function SectionHeader({
  section,
  collapsed,
  onToggle,
}: {
  section: PeopleSection;
  collapsed: boolean;
  onToggle: () => void;
}) {
  const { t } = useTranslation();
  return (
    <button type="button" className="fw-group-toggle" onClick={onToggle} aria-expanded={!collapsed}>
      <Icon
        icon="solar:alt-arrow-down-linear"
        className="fw-faint h-3 w-3 transition-transform"
        style={{ transform: collapsed ? "rotate(-90deg)" : undefined }}
      />
      <Icon icon={SECTION_META[section.key].icon} className="fw-faint h-3 w-3" />
      <span className="fw-label">{t(SECTION_META[section.key].labelKey)}</span>
      <span className="fw-label fw-num">{section.rows.length}</span>
      {section.key === "friends" && section.online > 0 && (
        <span className="fw-label fw-num ml-auto flex items-center gap-1.5">
          <span className="fw-dot" style={{ backgroundColor: "var(--fw-online)" }} />
          {t("friends.online_count", { count: section.online })}
        </span>
      )}
    </button>
  );
}

const FriendRow = memo(function FriendRow({
  friend,
  unread,
  onMenu,
}: {
  friend: FriendsFriendUser;
  unread: number;
  onMenu: OpenFriendMenu;
}) {
  const { t } = useTranslation();
  const isActive = useFriendsStore((s) => s.activeView === "chat" && s.activeChatFriend?.uuid === friend.uuid);
  const openChat = useFriendsStore((s) => s.openChat);
  const online = isOnlineState(friend.state);

  return (
    <button
      type="button"
      className="fw-row"
      data-active={isActive}
      {...prefetchOnHover(friend.uuid)}
      onClick={() => openChat(friend)}
      onContextMenu={(e) => onMenu(friend, e)}
    >
      <PlayerAvatar uuid={friend.uuid} name={friend.username} size={32} status={friend.state} dim={!online} />
      <span className="min-w-0 flex-1">
        <span className={`fw-name block truncate ${online ? "fw-ink" : "fw-muted"}`}>{friend.username}</span>
        <span className="fw-meta fw-faint block truncate">
          {online && friend.server
            ? t("friends.playing_on", { server: friend.server })
            : t(statusMeta(friend.state).labelKey)}
        </span>
      </span>
      <CountBadge count={unread} />
    </button>
  );
});

const ChatRow = memo(function ChatRow({
  chat,
  friend,
  unread,
  onMenu,
}: {
  chat: ComputedChat;
  friend: FriendsFriendUser;
  unread: number;
  onMenu: OpenFriendMenu;
}) {
  const { t } = useTranslation();
  const isActive = useFriendsStore((s) => s.activeView === "chat" && s.activeChatFriend?.uuid === friend.uuid);
  const openChat = useFriendsStore((s) => s.openChat);
  const currentUserUuid = useFriendsStore((s) => s.currentUser?.uuid);
  const latest = chat.latestMessage;
  const own = !!latest && latest.senderId.toLowerCase() === currentUserUuid?.toLowerCase();

  return (
    <button
      type="button"
      className="fw-row"
      data-active={isActive}
      {...prefetchOnHover(friend.uuid)}
      onClick={() => openChat(friend)}
      onContextMenu={(e) => onMenu(friend, e)}
    >
      <PlayerAvatar uuid={friend.uuid} name={friend.username} size={32} status={friend.state} />
      <span className="min-w-0 flex-1">
        <span className="flex items-baseline gap-2">
          <span className={`fw-name min-w-0 flex-1 truncate ${unread > 0 ? "fw-ink" : "fw-muted"}`}>{friend.username}</span>
          <span className="fw-meta fw-faint fw-num shrink-0">{formatListStamp(messageTime(latest), t)}</span>
        </span>
        <span className="flex items-center gap-2">
          <span className={`fw-meta block min-w-0 flex-1 truncate ${unread > 0 ? "fw-muted" : "fw-faint"}`}>
            {own && <span className="fw-faint">{t("chat.you_prefix")} </span>}
            {latest?.deletedAt ? <span className="italic">{t("chat.message_deleted")}</span> : latest?.content}
          </span>
          <CountBadge count={unread} />
        </span>
      </span>
    </button>
  );
});

function ListSkeleton() {
  return (
    <div className="space-y-1 pt-3">
      {[70, 52, 84, 60, 46].map((w, i) => (
        <div key={i} className="flex items-center gap-2.5 px-2 py-2">
          <span className="fw-skeleton h-8 w-8" />
          <span className="flex-1 space-y-1.5">
            <span className="fw-skeleton block h-2.5" style={{ width: `${w}%` }} />
            <span className="fw-skeleton block h-2 w-1/3" />
          </span>
        </div>
      ))}
    </div>
  );
}

function ListEmpty({ icon, title, body }: { icon: string; title: string; body?: string }) {
  return (
    <div className="flex flex-col items-center px-6 pt-12 text-center">
      <span className="fw-icon-tile mb-3">
        <Icon icon={icon} className="h-6 w-6" />
      </span>
      <p className="fw-name fw-muted">{title}</p>
      {body && <p className="fw-meta fw-faint mt-1">{body}</p>}
    </div>
  );
}
