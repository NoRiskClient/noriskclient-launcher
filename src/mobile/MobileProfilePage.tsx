import type { FriendsFriendUser } from "../store/friends-store";
import { PlayerProfileFor, type ProfileTarget } from "../components/friends/window/profile/PlayerProfileFor";
import { MOBILE_TAB_BAR_SPACE } from "./MobileTabBar";

interface MobileProfilePageProps {
  target: ProfileTarget;
  onBack: () => void;
  onMessage?: (friend: FriendsFriendUser) => void;
}

export function MobileProfilePage({ target, onBack, onMessage }: MobileProfilePageProps) {
  return (
    <div
      className="fw-root h-full overflow-y-auto overflow-x-hidden overscroll-contain !border-0 !bg-transparent !bg-none"
      style={{ paddingBottom: MOBILE_TAB_BAR_SPACE }}
    >
      <PlayerProfileFor target={target} onBack={onBack} onMessage={onMessage} heroTop="env(safe-area-inset-top)" />
    </div>
  );
}
