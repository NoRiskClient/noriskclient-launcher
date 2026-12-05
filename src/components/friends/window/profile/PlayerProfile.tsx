import { useEffect, useMemo, useState, type ReactNode } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { cn } from "../../../../lib/utils";
import { PLAIN_TEXT } from "../../../ui/typography";
import { formatPlayTime } from "../../../../lib/play-time";
import { useFriendsStore, type LoginStreak, type OnlineState } from "../../../../store/friends-store";
import { sameUuid } from "../../../../lib/uuid";
import { useMinecraftAuthStore } from "../../../../store/minecraft-auth-store";
import { useReportFlow } from "../../../moderation/useReportFlow";
import type { ReportTarget } from "../../../../lib/report-request";
import { useActionMenu, type ActionMenuItem } from "../../../ui/useActionMenu";
import { useBlockedPlayersStore, useIsBlocked } from "../../../../store/blocked-players-store";
import { useAsyncResource } from "../../../../hooks/useAsyncResource";
import { getPlayerMcRealProfile, getWishlist } from "../../../../services/player-profile-service";
import type { PlayerMcRealProfile, WishlistCard } from "../../../../types/player-profile";
import type { McRealPost } from "../../../../types/mcreal";
import { PlayerRig } from "../../../launcher/PlayerRig";
import { SkinRenderer } from "@noriskclient/nrc-skin-renderer/react";
import { WebGLBoundary } from "../../../WebGLBoundary";
import { usePlayerSkinTexture } from "../../../../hooks/useActiveSkinTexture";
import { useEquippedCosmetics } from "../../../../hooks/useEquippedCosmetics";
import { useSelectedIcon } from "../../../../hooks/useSelectedIcon";
import { McRealLightbox } from "../../../mcreal/McRealLightbox";
import { McRealViewer } from "./McRealViewer";
import { profileCacheKeys } from "./profile-prefetch";
import { isOnlineState, statusMeta } from "../status";
import { ServerCard, useServerPing } from "../rail/ServerCard";
import { formatRank, runningStreak } from "../rail/profile-summary";
import { McRealGrid, ProfileEmpty } from "./McRealGrid";
import { ShopCard } from "./ShopCard";

export interface ProfilePlayer {
  uuid: string;
  username: string;
  state: OnlineState | null;
  server: string | null;
  rank?: string | null;
  noriskPlus?: boolean;
  loginStreak?: LoginStreak | null;
}

interface PlayerProfileProps {
  player: ProfilePlayer;
  actions?: ReactNode;
  onBack?: () => void;
  heroTop?: string;
  wide?: boolean;
}

type Tab = "mcreals" | "pinned" | "wishlist";

const RIG_ZOOM = 0.56;


const TABS: { id: Tab; icon: string; labelKey: string }[] = [
  { id: "mcreals", icon: "solar:camera-bold", labelKey: "friends.profile_tab_mcreals" },
  { id: "pinned", icon: "solar:pin-bold", labelKey: "friends.profile_pinned" },
  { id: "wishlist", icon: "solar:gift-bold", labelKey: "friends.profile_wishlist" },
];

export function PlayerProfile({ player, actions, onBack, heroTop = "0px", wide = false }: PlayerProfileProps) {
  const { t, i18n } = useTranslation();
  const online = !!player.state && isOnlineState(player.state);
  const status = player.state ? statusMeta(player.state) : null;
  const server = online ? player.server : null;
  const ping = useServerPing(server);
  const [tab, setTab] = useState<Tab>("mcreals");
  const [opened, setOpened] = useState<McRealPost | null>(null);
  const isFriendsSelf = useFriendsStore((s) => sameUuid(s.currentUser?.uuid, player.uuid));
  const isActiveAccount = useMinecraftAuthStore((s) => sameUuid(s.activeAccount?.id, player.uuid));
  const isSelf = isFriendsSelf || isActiveAccount;
  const { report, block, unblock, reportSheet } = useReportFlow();
  const blocked = useIsBlocked(player.uuid);
  const loadBlocked = useBlockedPlayersStore((s) => s.load);
  useEffect(() => {
    if (!isSelf) void loadBlocked();
  }, [isSelf, loadBlocked]);
  const actionMenu = useActionMenu();

  const { data: mcreal } = useAsyncResource<PlayerMcRealProfile | null>(
    () => getPlayerMcRealProfile(player.uuid),
    [player.uuid],
    null,
    { cacheKey: profileCacheKeys.mcreal(player.uuid) },
  );
  const { data: wishlist, loading: wishlistLoading } = useAsyncResource<WishlistCard[]>(
    () => getWishlist(player.uuid),
    [player.uuid],
    [],
    { cacheKey: profileCacheKeys.wishlist(player.uuid) },
  );

  const pins = (mcreal?.pinned ?? []).filter((post): post is McRealPost => post !== null);
  const memberSince = mcreal?.memberSince
    ? new Intl.DateTimeFormat(i18n.language, { month: "long", year: "numeric" }).format(mcreal.memberSince)
    : null;
  const rank = player.rank && player.rank.toUpperCase() !== "DEFAULT" ? formatRank(player.rank) : null;

  const pills = (
    <div
      className={cn(
        "flex max-w-full items-center gap-1.5",
        wide ? "no-scrollbar justify-start overflow-x-auto whitespace-nowrap" : "flex-wrap justify-center",
      )}
    >
      {status && (
        <Pill className="fw-muted flex max-w-full items-center gap-1.5">
          <span className="fw-dot shrink-0" style={{ backgroundColor: status.color }} />
          <span className="truncate">{server && !wide ? t("friends.playing_on", { server }) : t(status.labelKey)}</span>
        </Pill>
      )}
      {memberSince && <Pill className="fw-faint">{t("friends.profile_member_since", { date: memberSince })}</Pill>}
      {player.noriskPlus && <Pill className="text-amber-300">NoRisk+</Pill>}
      {rank && <Pill>{rank}</Pill>}
    </div>
  );

  const reportTarget: ReportTarget = { kind: "player", accused: player.uuid, name: player.username };
  const playerMenuItems: ActionMenuItem[] = [
    blocked
      ? { id: "unblock", label: t("moderation.unblock_action"), icon: "solar:lock-unlocked-bold", onClick: () => void unblock({ userId: player.uuid, name: player.username }) }
      : { id: "block", label: t("moderation.block_action"), icon: "solar:forbidden-circle-bold", destructive: true, onClick: () => void block(reportTarget) },
    { id: "report", label: t("moderation.report_player_title", { name: player.username }), icon: "solar:flag-bold", destructive: true, onClick: () => report(reportTarget) },
  ];
  const allActions = (actions || !isSelf) && (
    <>
      {actions}
      {!isSelf && (
        <button
          type="button"
          className="fw-btn fw-btn-ghost h-11 w-11 !px-0"
          onClick={(event) => actionMenu.open(player.username, playerMenuItems, event)}
          aria-label={t("moderation.more_options")}
          title={t("moderation.more_options")}
        >
          <Icon icon="solar:menu-dots-bold" className="h-5 w-5" />
        </button>
      )}
    </>
  );

  const statValues = [
    { label: t("friends.profile_streak"), value: String(mcreal?.loginStreakDays ?? runningStreak(player.loginStreak)) },
    { label: t("friends.profile_mcreal_streak"), value: String(mcreal?.mcrealStreakDays ?? 0) },
    { label: t("friends.profile_play_time"), value: mcreal ? formatPlayTime(mcreal.playTimeMs) : "–" },
  ];

  const nowPlaying = server && (
    <div className={wide ? undefined : "mt-6 px-4"}>
      <p className="fw-meta fw-faint mb-2">{t("friends.profile_now_playing")}</p>
      <ServerCard address={server} ping={ping} />
    </div>
  );

  const tabBar = (
    <div
      className={cn("fw-line-b grid", wide ? "shrink-0 grid-flow-col justify-start gap-6" : "mt-6 grid-cols-3")}
      role="tablist"
    >
      {TABS.map((option) => (
        <button
          key={option.id}
          type="button"
          role="tab"
          aria-selected={tab === option.id}
          aria-label={t(option.labelKey)}
          onClick={() => setTab(option.id)}
          className={cn(
            "relative flex h-12 items-center justify-center gap-2 bg-transparent transition-colors",
            wide && "px-1",
            tab === option.id ? "fw-ink" : "fw-faint hover:text-white/70",
          )}
        >
          <Icon icon={option.icon} className={wide ? "h-5 w-5" : "h-6 w-6"} />
          {wide && <span className="fw-meta">{t(option.labelKey)}</span>}
          {tab === option.id && (
            <span
              className={cn("absolute bottom-0 h-0.5", wide ? "inset-x-0" : "inset-x-6")}
              style={{ backgroundColor: "var(--fw-accent)" }}
            />
          )}
        </button>
      ))}
    </div>
  );

  const tabContent = (
    <div className={wide ? "pt-4" : "pb-8"}>
      {tab === "mcreals" && (
        <McRealGrid
          columns={wide ? 4 : 3}
          gap={wide}
          posts={mcreal?.recent ?? []}
          empty={mcreal ? t("friends.profile_recent_empty") : null}
          onOpen={setOpened}
        />
      )}
      {tab === "pinned" && (
        <McRealGrid
          columns={wide ? 4 : 3}
          gap={wide}
          posts={pins}
          empty={mcreal ? t("friends.profile_pinned_empty") : null}
          onOpen={setOpened}
        />
      )}
      {tab === "wishlist" &&
        (wishlist.length > 0 ? (
          <div className={cn("grid gap-2 p-2", wide ? "grid-cols-4" : "grid-cols-2")}>
            {wishlist.map((item) => (
              <ShopCard key={item.id} item={item} />
            ))}
          </div>
        ) : (
          !wishlistLoading && (
            <ProfileEmpty text={t("friends.profile_wishlist_empty", { name: player.username })} />
          )
        ))}
    </div>
  );

  const shownPosts = tab === "pinned" ? pins : (mcreal?.recent ?? []);
  const openedIndex = opened ? shownPosts.findIndex((post) => post.id === opened.id) : -1;
  const lightbox =
    opened &&
    (wide && openedIndex >= 0 ? (
      <McRealViewer
        posts={shownPosts}
        index={openedIndex}
        onIndex={(index) => setOpened(shownPosts[index])}
        onClose={() => setOpened(null)}
      />
    ) : (
      <McRealLightbox post={opened} slot="primary" onClose={() => setOpened(null)} />
    ));

  if (wide) {
    return (
      <div className="flex h-full min-h-0">
        <aside className="fw-scroll flex w-96 shrink-0 flex-col overflow-y-auto border-r border-white/10 bg-black/20">
          <WideSkin uuid={player.uuid} name={player.username} />
          <div className="flex flex-col gap-4 px-6 pb-6 pt-4">
            {pills}
            {allActions && <div className="flex gap-2">{allActions}</div>}
            <div className="flex flex-col gap-3 border-t border-white/10 pt-4">
              {statValues.map((stat) => (
                <InfoRow key={stat.label} label={stat.label} value={stat.value} />
              ))}
            </div>
            {nowPlaying}
          </div>
        </aside>
        <div className="flex min-w-0 flex-1 flex-col px-8 pt-6">
          {tabBar}
          <div className="fw-scroll -mr-4 min-h-0 flex-1 overflow-y-auto pb-8 pr-4">{tabContent}</div>
        </div>
        {lightbox}
        {actionMenu.element}
        {reportSheet}
      </div>
    );
  }

  return (
    <div className="flex flex-col">
      <div
        className="relative flex shrink-0 items-end justify-center overflow-hidden"
        style={{
          height: `calc(${heroTop} + 320px)`,
          paddingTop: heroTop,
          background: "radial-gradient(ellipse 45% 16% at 50% 94%, rgba(0, 0, 0, 0.45), transparent 70%)",
        }}
      >
        <div className="mb-4" style={{ zoom: RIG_ZOOM }}>
          <PlayerRig playerName={player.username} playerId={player.uuid} />
        </div>
        {onBack && (
          <button
            type="button"
            onClick={onBack}
            aria-label={t("common.back")}
            className="absolute left-3 flex h-10 w-10 items-center justify-center rounded-full bg-black/35 text-white backdrop-blur-md"
            style={{ top: `calc(${heroTop} + 8px)` }}
          >
            <Icon icon="solar:alt-arrow-left-linear" className="h-5 w-5" />
          </button>
        )}
      </div>

      <div className="flex flex-col items-center px-5 pt-3 text-center">
        <h2 className="sr-only">{player.username}</h2>
        {pills}
      </div>

      {allActions && <div className="mt-5 flex gap-2 px-4">{allActions}</div>}
      <div className="mt-6 grid grid-cols-3 px-4">
        {statValues.map((stat, index) => (
          <Stat key={stat.label} value={stat.value} label={stat.label} divided={index > 0} />
        ))}
      </div>
      {nowPlaying}
      {tabBar}
      {tabContent}
      {lightbox}
      {actionMenu.element}
      {reportSheet}
    </div>
  );
}

function Pill({ children, className }: { children: ReactNode; className?: string }) {
  return <span className={cn("fw-meta shrink-0 rounded-full bg-white/[0.07] px-2.5 py-1", className)}>{children}</span>;
}

function Stat({ value, label, divided = false }: { value: string; label: string; divided?: boolean }) {
  return (
    <div className={cn("flex flex-col items-center text-center", divided && "border-l border-white/10")}>
      <span className={cn("fw-stat-value fw-num", PLAIN_TEXT)}>{value}</span>
      <span className="fw-meta fw-faint mt-0.5 truncate">{label}</span>
    </div>
  );
}

function WideSkin({ uuid, name }: { uuid: string; name: string }) {
  const { textureUrl, variant } = usePlayerSkinTexture(uuid);
  const { cosmetics } = useEquippedCosmetics(uuid);
  const icon = useSelectedIcon(uuid);
  const nametag = useMemo(() => ({ text: name, iconUrl: icon.url, iconPlus: icon.plus }), [name, icon.url, icon.plus]);
  const equipped = useMemo(() => cosmetics.map((c) => ({ id: c.cosmeticId, type: c.type, urls: c.urls })), [cosmetics]);
  return (
    <div
      className="h-[22rem] w-full shrink-0 pt-4"
      style={{
        backgroundImage:
          "radial-gradient(ellipse 40% 5% at 50% 90%, rgba(0, 0, 0, 0.55), transparent 70%), radial-gradient(circle at 50% 35%, rgba(var(--fw-a), 0.18), transparent 65%)",
      }}
    >
      {textureUrl && (
        <WebGLBoundary label="friend profile skin" fallback={null}>
          <SkinRenderer
            textureUrl={textureUrl}
            variant={variant}
            cosmetics={equipped}
            nametag={nametag}
            zoom={1.6}
            draggable
            dragAxis="yaw"
            fps={30}
            style={{ width: "100%", height: "100%" }}
          />
        </WebGLBoundary>
      )}
    </div>
  );
}

function InfoRow({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex items-baseline justify-between gap-3">
      <span className="fw-meta fw-faint shrink-0">{label}</span>
      <span className={cn("fw-num truncate text-white", PLAIN_TEXT)}>{value}</span>
    </div>
  );
}
