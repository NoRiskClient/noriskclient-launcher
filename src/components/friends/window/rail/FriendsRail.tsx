import { useTranslation } from "react-i18next";
import type { FriendsFriendUser } from "../../../../store/friends-store";
import { AdPanel, FRIENDS_AD_SLOT, useAdSize } from "../../../ads/AdCard";
import { isOnlineState } from "../status";
import { ProfileSection } from "./ProfileSection";
import { CallSection } from "../../../voice/CallSection";
import { useChatCallState } from "../../../voice/hooks";
import { ServerCard, useServerPing } from "./ServerCard";
import { profileSummary } from "./profile-summary";

export function FriendsRail({ friend }: { friend: FriendsFriendUser }) {
  const { t } = useTranslation();
  const ad = useAdSize(FRIENDS_AD_SLOT);
  const online = isOnlineState(friend.state);
  const server = online ? friend.server : null;
  const ping = useServerPing(server);
  const profile = profileSummary(friend, online, t);

  const inCall = useChatCallState(friend.uuid).shown;

  if (!server && !ad && !profile && !inCall) return null;

  return (
    <aside className="fw-pane fw-line-l flex w-[326px] shrink-0 flex-col overflow-hidden">
      <div className="fw-scroll min-h-0 flex-1 space-y-5 px-3 pb-4 pt-4">
        <CallSection peer={friend.uuid} />
        {server && (
          <section>
            <p className="fw-label mb-2">{t("friends.profile_now_playing")}</p>
            <ServerCard address={server} ping={ping} />
          </section>
        )}
        {profile && !inCall && <ProfileSection profile={profile} />}
      </div>
      <AdPanel slot={FRIENDS_AD_SLOT} className="mx-3 mb-3" />
    </aside>
  );
}
