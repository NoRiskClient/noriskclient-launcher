import { useFriendsStore, type FriendsFriendUser } from "../../../../store/friends-store";
import { sameUuid } from "../../../../lib/uuid";
import { FriendProfile } from "./FriendProfile";
import { PlayerProfile } from "./PlayerProfile";

export interface ProfileTarget {
  uuid: string;
  username: string;
}

interface PlayerProfileForProps {
  target: ProfileTarget;
  onBack: () => void;
  onMessage?: (friend: FriendsFriendUser) => void;
  heroTop?: string;
}

export function PlayerProfileFor({ target, onBack, onMessage, heroTop }: PlayerProfileForProps) {
  const me = useFriendsStore((s) => (sameUuid(s.currentUser?.uuid, target.uuid) ? s.currentUser : null));
  const friend = useFriendsStore((s) => s.friends.find((candidate) => sameUuid(candidate.uuid, target.uuid)));
  if (friend && onMessage) {
    return <FriendProfile friend={friend} onBack={onBack} onMessage={() => onMessage(friend)} heroTop={heroTop} />;
  }
  const known = me ?? friend;
  return (
    <PlayerProfile
      player={{ ...target, state: known?.state ?? null, server: known?.server ?? null }}
      onBack={onBack}
      heroTop={heroTop}
    />
  );
}
