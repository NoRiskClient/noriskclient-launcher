import { useMemo, useRef, useState, type FormEvent, type ReactNode } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { useMinecraftAuthStore } from "../../store/minecraft-auth-store";
import { useSettingsModalStore } from "../../store/settings-modal-store";
import { useFriendsStore } from "../../store/friends-store";
import { useChatStore } from "../../store/chat-store";
import { useThemeStore } from "../../store/useThemeStore";
import type { MinecraftAccount } from "../../types/minecraft";
import { PlayerAvatar } from "../../components/friends/window/PlayerAvatar";
import { StatusOptions } from "../../components/friends/window/SelfBar";
import { isOnlineState, statusMeta } from "../../components/friends/window/status";
import { withAlpha } from "../../lib/color";
import { tapHaptic } from "../../lib/haptics";
import { cn } from "../../lib/utils";
import { accountDisplayName } from "../../lib/account";
import { MOBILE_TAB_BAR_SPACE } from "../MobileTabBar";
import { MobileSheet } from "../MobileSheet";
import { glassSurface } from "../glass";
import { MobileProfilePage } from "../MobileProfilePage";
import { AccountDeletion } from "./AccountDeletion";
import { MobileStack } from "../MobileStack";
import { useLongPress } from "../../hooks/useLongPress";
import { SearchStyleInput } from "../../components/ui/Input";
import { Button } from "../../components/ui/buttons/Button";
import { parseErrorMessage } from "../../utils/error-utils";
import "../../components/friends/window/friends-window.css";

export function MeScreen({ onOpenFriends }: { onOpenFriends: () => void }) {
  const { t } = useTranslation();
  const accent = useThemeStore((s) => s.accentColor.value);
  const activeAccount = useMinecraftAuthStore((s) => s.activeAccount);
  const removeAccount = useMinecraftAuthStore((s) => s.removeAccount);
  const openSettings = useSettingsModalStore((s) => s.open);
  const [choosingStatus, setChoosingStatus] = useState(false);
  const [showingProfile, setShowingProfile] = useState(false);

  const page = (
    <div
      className="fw-root h-full overflow-y-auto overflow-x-hidden overscroll-contain !border-0 !bg-transparent !bg-none pt-[env(safe-area-inset-top)]"
      style={{ paddingBottom: MOBILE_TAB_BAR_SPACE }}
    >
      <ProfileHero
        accent={accent}
        onChooseStatus={() => setChoosingStatus(true)}
        onOpenFriends={onOpenFriends}
        onOpenProfile={() => setShowingProfile(true)}
      />

      <div className="space-y-5 px-4 pt-2">
        <AccountSwitcher accent={accent} />

        <GlassGroup accent={accent}>
          <GlassRow icon="solar:settings-bold" label={t("nav.settings")} accent={accent} onClick={() => openSettings()} />
        </GlassGroup>

        {activeAccount && (
          <GlassGroup accent={accent}>
            <button
              type="button"
              className="w-full bg-transparent py-3.5 text-center font-minecraft text-lg normal-case text-red-400 active:bg-white/5"
              onClick={() => void removeAccount(activeAccount.id)}
            >
              {t("mobile.me.sign_out", { name: accountDisplayName(activeAccount) })}
            </button>
          </GlassGroup>
        )}

        {activeAccount && (
          <GlassGroup accent={accent}>
            <AccountDeletion account={activeAccount} />
          </GlassGroup>
        )}
      </div>

      {choosingStatus && <StatusSheet onClose={() => setChoosingStatus(false)} />}
    </div>
  );

  return (
    <MobileStack open={showingProfile && !!activeAccount} base={page} onClose={() => setShowingProfile(false)}>
      {activeAccount && (
        <MobileProfilePage
          target={{ uuid: activeAccount.id, username: accountDisplayName(activeAccount) }}
          onBack={() => setShowingProfile(false)}
        />
      )}
    </MobileStack>
  );
}

function ProfileHero({
  accent,
  onChooseStatus,
  onOpenFriends,
  onOpenProfile,
}: {
  accent: string;
  onChooseStatus: () => void;
  onOpenFriends: () => void;
  onOpenProfile: () => void;
}) {
  const { t } = useTranslation();
  const activeAccount = useMinecraftAuthStore((s) => s.activeAccount);
  const friendsUser = useFriendsStore((s) => s.currentUser);
  const friends = useFriendsStore((s) => s.friends);
  const chats = useChatStore((s) => s.chats);
  const online = useMemo(() => friends.filter((f) => isOnlineState(f.state)).length, [friends]);

  if (!activeAccount) return null;
  const status = friendsUser ? statusMeta(friendsUser.state, true) : null;

  return (
    <section className="relative flex flex-col items-center px-4 pb-4 pt-8 text-center">
      <div
        className="pointer-events-none absolute left-1/2 top-2 h-56 w-56 -translate-x-1/2 blur-3xl"
        style={{ background: `radial-gradient(circle, ${withAlpha(accent, 0.55)}, transparent 70%)` }}
      />
      <button
        type="button"
        className="themed-head relative overflow-hidden"
        onClick={onOpenProfile}
        aria-label={t("mobile.me.open_profile")}
      >
        <PlayerAvatar uuid={activeAccount.id} name={accountDisplayName(activeAccount)} size={104} />
      </button>
      <h1 className="relative mt-4 font-minecraft text-3xl normal-case text-white">{accountDisplayName(activeAccount)}</h1>

      {status && (
        <button
          type="button"
          onClick={onChooseStatus}
          className="themed-radius relative mt-3 flex items-center gap-2 px-4 py-1.5 backdrop-blur-xl active:brightness-125"
          style={glassSurface(accent)}
        >
          <span className="fw-dot" style={{ backgroundColor: status.color }} />
          <span className="font-minecraft text-sm normal-case text-white/90">{t(status.labelKey)}</span>
          <Icon icon="solar:alt-arrow-down-linear" className="h-4 w-4 text-white/60" />
        </button>
      )}

      <div className="relative mt-6 grid w-full grid-cols-3 gap-2">
        <Stat value={friends.length} label={t("mobile.me.friends")} onClick={onOpenFriends} accent={accent} />
        <Stat value={online} label={t("friends.online")} onClick={onOpenFriends} accent={accent} highlight />
        <Stat value={chats.length} label={t("mobile.friends.chats")} onClick={onOpenFriends} accent={accent} />
      </div>
    </section>
  );
}

interface StatProps {
  value: number;
  label: string;
  onClick: () => void;
  accent: string;
  highlight?: boolean;
}

function Stat({ value, label, onClick, accent, highlight = false }: StatProps) {
  return (
    <button
      type="button"
      onClick={onClick}
      className="themed-radius flex flex-col items-center gap-0.5 py-3 backdrop-blur-xl active:brightness-125"
      style={glassSurface(accent)}
    >
      <span className="font-minecraft text-2xl normal-case text-white" style={highlight ? { color: accent } : undefined}>
        {value}
      </span>
      <span className="font-minecraft text-xs normal-case text-white/50">{label}</span>
    </button>
  );
}

function AccountSwitcher({ accent }: { accent: string }) {
  const { t } = useTranslation();
  const accounts = useMinecraftAuthStore((s) => s.accounts);
  const activeAccount = useMinecraftAuthStore((s) => s.activeAccount);
  const setActiveAccount = useMinecraftAuthStore((s) => s.setActiveAccount);
  const addAccount = useMinecraftAuthStore((s) => s.addAccount);
  const [reviewing, setReviewing] = useState(false);
  const longPressed = useRef(false);
  const addPress = useLongPress(() => {
    longPressed.current = true;
    tapHaptic();
    setReviewing(true);
  });

  const onAdd = () => {
    if (longPressed.current) {
      longPressed.current = false;
      return;
    }
    void addAccount();
  };

  const switchTo = (account: MinecraftAccount) => {
    if (account.id === activeAccount?.id) return;
    tapHaptic();
    void setActiveAccount(account.id);
  };

  return (
    <GlassGroup title={t("mobile.me.accounts")} accent={accent}>
      <div className="no-scrollbar flex gap-4 overflow-x-auto px-4 pb-4 pt-1">
        {accounts.map((account) => {
          const active = account.id === activeAccount?.id;
          return (
            <button
              key={account.id}
              type="button"
              onClick={() => switchTo(account)}
              className="flex w-16 shrink-0 flex-col items-center gap-1.5 bg-transparent"
            >
              <span className="relative">
                <span className={cn("themed-head block overflow-hidden", !active && "opacity-60")}>
                  <PlayerAvatar uuid={account.id} name={accountDisplayName(account)} size={56} />
                </span>
                {active && (
                  <Icon
                    icon="solar:check-circle-bold"
                    className="absolute -bottom-1.5 -right-1.5 h-6 w-6"
                    style={{ color: accent, filter: "drop-shadow(0 1px 3px rgba(0,0,0,0.6))" }}
                  />
                )}
              </span>
              <span className={cn("w-full truncate font-minecraft text-xs normal-case", active ? "text-white" : "text-white/50")}>
                {accountDisplayName(account)}
              </span>
            </button>
          );
        })}
        <button
          type="button"
          onClick={onAdd}
          onContextMenu={(event) => event.preventDefault()}
          {...addPress}
          onPointerDown={(event) => {
            longPressed.current = false;
            addPress.onPointerDown?.(event);
          }}
          className="flex w-16 shrink-0 select-none flex-col items-center gap-1.5 bg-transparent"
        >
          <span
            className="themed-head flex h-14 w-14 items-center justify-center border border-dashed"
            style={{ borderColor: `${accent}66`, color: accent }}
          >
            <Icon icon="solar:add-circle-bold" className="h-7 w-7" />
          </span>
          <span className="w-full truncate font-minecraft text-xs normal-case text-white/50">
            {t("mobile.me.add_short")}
          </span>
        </button>
      </div>
      {reviewing && <ReviewLoginSheet onClose={() => setReviewing(false)} />}
    </GlassGroup>
  );
}

function ReviewLoginSheet({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  const reviewLogin = useMinecraftAuthStore((s) => s.reviewLogin);
  const [code, setCode] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (!code.trim() || busy) return;
    setBusy(true);
    setError(undefined);
    try {
      await reviewLogin(code.trim());
      onClose();
    } catch (err) {
      setError(parseErrorMessage(err));
      setBusy(false);
    }
  };

  return (
    <MobileSheet title={t("mobile.me.review_title")} onClose={onClose}>
      <form onSubmit={submit} className="space-y-3 px-4 pb-4">
        <SearchStyleInput
          type="password"
          value={code}
          onChange={(event) => setCode(event.target.value)}
          placeholder={t("mobile.me.review_code")}
          icon="solar:key-bold"
          error={error}
          autoCapitalize="off"
          autoCorrect="off"
        />
        <Button type="submit" variant="flat" disabled={busy || !code.trim()} widthClassName="w-full">
          {t("mobile.me.review_submit")}
        </Button>
      </form>
    </MobileSheet>
  );
}

function GlassGroup({ title, accent, children }: { title?: string; accent: string; children: ReactNode }) {
  return (
    <section className="themed-radius overflow-hidden backdrop-blur-xl" style={glassSurface(accent)}>
      {title && <h2 className="px-4 pb-1 pt-3 font-minecraft text-sm normal-case text-white/50">{title}</h2>}
      {children}
    </section>
  );
}

function GlassRow({ icon, label, accent, onClick }: { icon: string; label: string; accent: string; onClick: () => void }) {
  return (
    <button
      type="button"
      onClick={onClick}
      className="flex w-full items-center gap-3 border-b bg-transparent px-4 py-3 text-left last:border-b-0 active:bg-white/5"
      style={{ borderColor: `${accent}22` }}
    >
      <span
        className="themed-radius flex h-9 w-9 shrink-0 items-center justify-center"
        style={{ backgroundColor: withAlpha(accent, 0.22), color: accent }}
      >
        <Icon icon={icon} className="h-5 w-5" />
      </span>
      <span className="flex-1 font-minecraft text-base normal-case text-white">{label}</span>
      <Icon icon="solar:alt-arrow-right-linear" className="h-5 w-5 text-white/30" />
    </button>
  );
}

function StatusSheet({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  const friendsUser = useFriendsStore((s) => s.currentUser);
  if (!friendsUser) return null;
  return (
    <MobileSheet title={t("mobile.me.status")} onClose={onClose}>
      <div className="fw-root !border-0 !bg-transparent !bg-none">
        <StatusOptions current={friendsUser.state} onPicked={onClose} />
      </div>
    </MobileSheet>
  );
}
