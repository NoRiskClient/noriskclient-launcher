import { useState, type ReactNode } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { cn } from "../../../../lib/utils";
import type { LoginStreak, OnlineState } from "../../../../store/friends-store";
import { useAsyncResource } from "../../../../hooks/useAsyncResource";
import { useSelectedIcon } from "../../../../hooks/useSelectedIcon";
import { getPlayerMcRealProfile, getWishlist } from "../../../../services/player-profile-service";
import type { PlayerMcRealProfile, WishlistCard } from "../../../../types/player-profile";
import type { McRealPost } from "../../../../types/mcreal";
import { PlayerRig } from "../../../launcher/PlayerRig";
import { McRealLightbox } from "../../../mcreal/McRealLightbox";
import { isOnlineState, statusMeta } from "../status";
import { ServerCard, useServerPing } from "../rail/ServerCard";
import { formatRank, runningStreak } from "../rail/profile-summary";
import { McRealGrid, ProfileEmpty } from "./McRealGrid";
import { ShopCard } from "./ShopCard";

export interface ProfilePlayer {
  uuid: string;
  username: string;
  state: OnlineState;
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
}

type Tab = "mcreals" | "pinned" | "wishlist";

const MINUTE = 60 * 1000;
const HOUR = 60 * MINUTE;
const RIG_ZOOM = 0.6;

const playTime = (ms: number) => (ms < HOUR ? `${Math.floor(ms / MINUTE)} min` : `${Math.floor(ms / HOUR)} h`);

const TABS: { id: Tab; icon: string; labelKey: string }[] = [
  { id: "mcreals", icon: "solar:camera-bold", labelKey: "friends.profile_tab_mcreals" },
  { id: "pinned", icon: "solar:pin-bold", labelKey: "friends.profile_pinned" },
  { id: "wishlist", icon: "solar:gift-bold", labelKey: "friends.profile_wishlist" },
];

export function PlayerProfile({ player, actions, onBack, heroTop = "0px" }: PlayerProfileProps) {
  const { t, i18n } = useTranslation();
  const icon = useSelectedIcon(player.uuid);
  const online = isOnlineState(player.state);
  const status = statusMeta(player.state);
  const server = online ? player.server : null;
  const ping = useServerPing(server);
  const [tab, setTab] = useState<Tab>("mcreals");
  const [opened, setOpened] = useState<McRealPost | null>(null);

  const { data: mcreal } = useAsyncResource<PlayerMcRealProfile | null>(
    () => getPlayerMcRealProfile(player.uuid),
    [player.uuid],
    null,
  );
  const { data: wishlist, loading: wishlistLoading } = useAsyncResource<WishlistCard[]>(
    () => getWishlist(player.uuid),
    [player.uuid],
    [],
  );

  const pins = (mcreal?.pinned ?? []).filter((post): post is McRealPost => post !== null);
  const memberSince = mcreal?.memberSince
    ? new Intl.DateTimeFormat(i18n.language, { month: "long", year: "numeric" }).format(mcreal.memberSince)
    : null;
  const rank = player.rank && player.rank.toUpperCase() !== "DEFAULT" ? formatRank(player.rank) : null;

  return (
    <div className="flex flex-col">
      <div
        className="relative flex h-[320px] shrink-0 items-end justify-center overflow-hidden"
        style={{
          paddingTop: heroTop,
          background: "radial-gradient(ellipse 45% 16% at 50% 94%, rgba(0, 0, 0, 0.45), transparent 70%)",
        }}
      >
        <div className="mb-1" style={{ zoom: RIG_ZOOM }}>
          <PlayerRig playerName={null} playerId={player.uuid} />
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
        <div className="flex items-center gap-2">
          <h2 className="fw-title text-3xl">{player.username}</h2>
          {icon.url && (
            <span className="relative h-6 w-6 shrink-0 overflow-hidden">
              <img
                src={icon.url}
                alt=""
                className="absolute left-0 h-12 w-6 max-w-none [image-rendering:pixelated]"
                style={{ top: icon.plus ? "-100%" : 0 }}
              />
            </span>
          )}
        </div>
        <p className="fw-meta fw-muted mt-1 flex max-w-full items-center gap-1.5 truncate">
          <span className="fw-dot shrink-0" style={{ backgroundColor: status.color }} />
          <span className="truncate">{server ? t("friends.playing_on", { server }) : t(status.labelKey)}</span>
        </p>
        {(memberSince || player.noriskPlus || rank) && (
          <div className="mt-2.5 flex flex-wrap items-center justify-center gap-1.5">
            {player.noriskPlus && <Pill className="text-amber-300">NoRisk+</Pill>}
            {rank && <Pill>{rank}</Pill>}
            {memberSince && <Pill className="fw-faint">{t("friends.profile_member_since", { date: memberSince })}</Pill>}
          </div>
        )}
      </div>

      {actions && <div className="mt-5 flex gap-2 px-4">{actions}</div>}

      <div className="mt-6 grid grid-cols-3 px-4">
        <Stat value={String(mcreal?.loginStreakDays ?? runningStreak(player.loginStreak))} label={t("friends.profile_streak")} />
        <Stat value={String(mcreal?.mcrealStreakDays ?? 0)} label={t("friends.profile_mcreal_streak")} divided />
        <Stat value={mcreal ? playTime(mcreal.playTimeMs) : "–"} label={t("friends.profile_play_time")} divided />
      </div>

      {server && (
        <div className="mt-6 px-4">
          <p className="fw-label mb-2">{t("friends.profile_now_playing")}</p>
          <ServerCard address={server} ping={ping} />
        </div>
      )}

      <div className="fw-line-b mt-6 grid grid-cols-3" role="tablist">
        {TABS.map((option) => (
          <button
            key={option.id}
            type="button"
            role="tab"
            aria-selected={tab === option.id}
            aria-label={t(option.labelKey)}
            onClick={() => setTab(option.id)}
            className={cn("relative flex h-12 items-center justify-center bg-transparent", tab === option.id ? "fw-ink" : "fw-faint")}
          >
            <Icon icon={option.icon} className="h-6 w-6" />
            {tab === option.id && <span className="absolute inset-x-6 bottom-0 h-0.5 bg-[var(--fw-accent)]" />}
          </button>
        ))}
      </div>

      <div className="pb-8">
        {tab === "mcreals" && (
          <McRealGrid posts={mcreal?.recent ?? []} empty={mcreal ? t("friends.profile_recent_empty") : null} onOpen={setOpened} />
        )}
        {tab === "pinned" && <McRealGrid posts={pins} empty={mcreal ? t("friends.profile_pinned_empty") : null} onOpen={setOpened} />}
        {tab === "wishlist" &&
          (wishlist.length > 0 ? (
            <div className="grid grid-cols-2 gap-2 p-2">
              {wishlist.map((item) => (
                <ShopCard key={item.id} item={item} />
              ))}
            </div>
          ) : (
            !wishlistLoading && <ProfileEmpty text={t("friends.profile_wishlist_empty", { name: player.username })} />
          ))}
      </div>

      {opened && <McRealLightbox post={opened} slot="primary" onClose={() => setOpened(null)} />}
    </div>
  );
}

function Pill({ children, className }: { children: ReactNode; className?: string }) {
  return <span className={cn("fw-meta rounded-full bg-white/[0.07] px-2.5 py-1", className)}>{children}</span>;
}

function Stat({ value, label, divided = false }: { value: string; label: string; divided?: boolean }) {
  return (
    <div className={cn("flex flex-col items-center text-center", divided && "border-l border-white/10")}>
      <span className="fw-stat-value fw-num">{value}</span>
      <span className="fw-meta fw-faint mt-0.5 truncate">{label}</span>
    </div>
  );
}
