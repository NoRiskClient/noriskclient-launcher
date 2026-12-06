import { PLAY_RIG_OUTLINE, PlayerRig } from "../../components/launcher/PlayerRig";
import { accountDisplayName } from "../../lib/account";
import { PlayRetroGrid } from "../../components/effects/PlayRetroGrid";
import { useMinecraftAuthStore } from "../../store/minecraft-auth-store";

export function HomeScreen() {
  const account = useMinecraftAuthStore((s) => s.activeAccount);

  return (
    <div className="relative flex h-full items-center justify-center px-4 pt-[env(safe-area-inset-top)]">
      <PlayRetroGrid className="pointer-events-none absolute inset-0" />
      <div className="relative flex w-full max-w-[500px] flex-col items-center">
        <PlayerRig playerName={account ? accountDisplayName(account) : undefined} outline={PLAY_RIG_OUTLINE} />
      </div>
    </div>
  );
}
