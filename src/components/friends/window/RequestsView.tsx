import { memo, useEffect, useState } from "react";
import { Virtuoso } from "react-virtuoso";
import { Icon } from "@iconify/react";
import { IconButton } from "../../ui/buttons/IconButton";
import { useTranslation } from "react-i18next";
import { useFriendsStore, type FriendRequestWithUsers } from "../../../store/friends-store";
import { toast } from "../../ui/GlobalToaster";
import { translateApiError } from "../../../utils/nrc-error-translations";
import { isMobile } from "../../../lib/platform";
import { cn } from "../../../lib/utils";
import { AddFriendForm } from "./AddFriendForm";
import { PlayerAvatar } from "./PlayerAvatar";
import { ViewHeader } from "./ViewHeader";
import { useBlockedPlayersStore } from "../../../store/blocked-players-store";
import { useReportFlow } from "../../moderation/useReportFlow";
import type { BlockedPlayer } from "../../../types/report";

interface RequestsViewProps {
  incoming: FriendRequestWithUsers[];
  outgoing: FriendRequestWithUsers[];
}

export function RequestsView({ incoming, outgoing }: RequestsViewProps) {
  const { t } = useTranslation();
  const blocked = useBlockedPlayersStore((s) => s.players);
  const loadBlocked = useBlockedPlayersStore((s) => s.load);
  const [view, setView] = useState<"requests" | "blocked">("requests");
  const empty = incoming.length === 0 && outgoing.length === 0;
  const [scroller, setScroller] = useState<HTMLDivElement | null>(null);

  useEffect(() => {
    void loadBlocked();
  }, [loadBlocked]);

  const tabs = (
    <div className={cn("flex items-center gap-1", isMobile ? "px-5 pt-3" : "ml-2 border-l border-white/10 pl-3")} role="tablist">
      <ViewTab active={view === "requests"} label={t("friends.requests_tab")} onClick={() => setView("requests")} />
      <ViewTab
        active={view === "blocked"}
        label={`${t("moderation.blocked_section")} ${blocked.length || ""}`.trim()}
        onClick={() => setView("blocked")}
      />
    </div>
  );

  return (
    <section className="flex min-h-0 min-w-0 flex-1 flex-col">
      <ViewHeader icon="solar:inbox-bold" title={t("friends.requests_title")}>
        {!isMobile && tabs}
      </ViewHeader>
      {isMobile && tabs}
      <div ref={setScroller} className="fw-scroll min-h-0 flex-1">
        {view === "blocked" ? (
          <div className="px-6 py-6">
            <BlockedList players={blocked} />
          </div>
        ) : (
          <div className="px-6 py-6">
            <div className="max-w-[620px]">
              <div className="fw-label mb-2">{t("friends.add_friend")}</div>
              <AddFriendForm autoFocus={!isMobile} />
              <p className="fw-meta fw-faint mt-2">{t("friends.add_friend_hint")}</p>
            </div>

            {empty ? (
              <div className="fw-line-t mt-8 flex flex-col items-center pt-10 text-center">
                <span className="fw-icon-tile mb-3">
                  <Icon icon="solar:inbox-bold" className="h-6 w-6" />
                </span>
                <p className="fw-name fw-muted">{t("friends.no_requests_title")}</p>
                <p className="fw-meta fw-faint mt-1">{t("friends.no_requests_hint")}</p>
              </div>
            ) : (
              scroller && (
                <>
                  <RequestSection label={t("friends.incoming")} requests={incoming} type="incoming" scroller={scroller} />
                  <RequestSection label={t("friends.sent")} requests={outgoing} type="outgoing" scroller={scroller} />
                </>
              )
            )}
          </div>
        )}
      </div>
    </section>
  );
}

function RequestSection({
  label,
  requests,
  type,
  scroller,
}: {
  label: string;
  requests: FriendRequestWithUsers[];
  type: "incoming" | "outgoing";
  scroller: HTMLElement;
}) {
  if (requests.length === 0) return null;
  return (
    <div className="mt-8">
      <div className="fw-line-b flex items-center gap-2 pb-2">
        <span className="fw-label">{label}</span>
        <span className="fw-label fw-num">{requests.length}</span>
      </div>
      <Virtuoso
        customScrollParent={scroller}
        data={requests}
        computeItemKey={(_, r) => r.id}
        itemContent={(_, r) => <RequestRow request={r} type={type} />}
      />
    </div>
  );
}

function ViewTab({ active, label, onClick }: { active: boolean; label: string; onClick: () => void }) {
  return (
    <button
      type="button"
      role="tab"
      aria-selected={active}
      onClick={onClick}
      className={cn(
        "themed-radius fw-meta px-2.5 transition-colors",
        isMobile ? "flex-1 py-2.5" : "py-1",
        active ? "fw-ink bg-white/10" : "fw-faint bg-transparent hover:bg-white/5 hover:text-white",
      )}
    >
      {label}
    </button>
  );
}

function BlockedList({ players }: { players: BlockedPlayer[] }) {
  const { t } = useTranslation();
  const { unblock } = useReportFlow();
  const [busy, setBusy] = useState<string | null>(null);

  if (players.length === 0) {
    return (
      <div className="flex flex-col items-center pt-10 text-center">
        <span className="fw-icon-tile mb-3">
          <Icon icon="solar:forbidden-circle-bold" className="h-6 w-6" />
        </span>
        <p className="fw-name fw-muted">{t("moderation.no_blocked_title")}</p>
      </div>
    );
  }

  const run = async (player: BlockedPlayer, name: string) => {
    setBusy(player.userId);
    await unblock({ userId: player.userId, name });
    setBusy(null);
  };

  return (
    <div>
      <div className="fw-line-b flex items-center gap-2 pb-2">
        <span className="fw-label">{t("moderation.blocked_section")}</span>
        <span className="fw-label fw-num">{players.length}</span>
      </div>
      {players.map((player) => {
        const name = player.name ?? player.userId;
        return (
          <div key={player.userId} className="fw-sep flex items-center gap-3 py-3">
            <PlayerAvatar uuid={player.userId} name={name} size={36} />
            <div className="min-w-0 flex-1">
              <p className="fw-name fw-ink truncate">{name}</p>
              <p className="fw-meta fw-faint truncate">{t("moderation.blocked_hint")}</p>
            </div>
            <RequestAction
              tone="group-hover:text-white"
              icon="solar:lock-unlocked-bold"
              label={t("moderation.unblock_action")}
              busy={busy === player.userId}
              disabled={busy !== null}
              onClick={() => void run(player, name)}
            />
          </div>
        );
      })}
    </div>
  );
}

const RequestRow = memo(function RequestRow({
  request,
  type,
}: {
  request: FriendRequestWithUsers;
  type: "incoming" | "outgoing";
}) {
  const { t } = useTranslation();
  const currentUser = useFriendsStore((s) => s.currentUser);
  const acceptRequest = useFriendsStore((s) => s.acceptRequest);
  const denyRequest = useFriendsStore((s) => s.denyRequest);
  const [busy, setBusy] = useState<"accept" | "deny" | null>(null);

  const other = request.users.find((u) => u.uuid.toLowerCase() !== currentUser?.uuid?.toLowerCase());
  if (!other) return null;

  const run = async (kind: "accept" | "deny") => {
    if (busy) return;
    setBusy(kind);
    try {
      if (kind === "accept") {
        await acceptRequest(other.uuid);
        toast.success(t("friends.now_friends", { name: other.username }));
      } else {
        await denyRequest(other.uuid);
      }
    } catch (e) {
      toast.error(translateApiError(e));
      setBusy(null);
    }
  };

  return (
    <div className="fw-sep flex items-center gap-3 py-3">
      <PlayerAvatar uuid={other.uuid} name={other.username} size={36} />
      <div className="min-w-0 flex-1">
        <p className="fw-name fw-ink truncate">{other.username}</p>
        <p className="fw-meta fw-faint truncate">
          {type === "incoming" ? t("friends.wants_to_be_friends") : t("friends.request_waiting")}
        </p>
      </div>
      {type === "incoming" ? (
        <div className="flex gap-1.5">
          <RequestAction
            tone="group-hover:text-red-400"
            icon="solar:close-circle-linear"
            label={t("common.deny")}
            busy={busy === "deny"}
            disabled={!!busy}
            onClick={() => run("deny")}
          />
          <RequestAction
            tone="group-hover:text-green-400"
            icon="solar:check-circle-linear"
            label={t("common.accept")}
            busy={busy === "accept"}
            disabled={!!busy}
            onClick={() => run("accept")}
          />
        </div>
      ) : (
        <RequestAction
          tone="group-hover:text-white"
          icon="solar:close-circle-linear"
          label={t("friends.cancel_request")}
          busy={!!busy}
          disabled={!!busy}
          onClick={() => run("deny")}
        />
      )}
    </div>
  );
});

function RequestAction({
  tone,
  icon,
  label,
  busy,
  disabled,
  onClick,
}: {
  tone: string;
  icon: string;
  label: string;
  busy: boolean;
  disabled: boolean;
  onClick: () => void;
}) {
  return (
    <IconButton
      variant="ghost"
      size="sm"
      className="group !rounded-full"
      onClick={onClick}
      disabled={disabled}
      aria-label={label}
      icon={<Icon icon={busy ? "svg-spinners:ring-resize" : icon} className={`h-5 w-5 text-white/60 transition-colors ${tone}`} />}
    />
  );
}
