import type { FriendsFriendUser } from "../../../../store/friends-store";
import { FriendProfile } from "./FriendProfile";

interface FriendProfilePageProps {
  friend: FriendsFriendUser;
  onBack: () => void;
}

export function FriendProfilePage({ friend, onBack }: FriendProfilePageProps) {
  return (
    <section className="fw-scroll min-h-0 min-w-0 flex-1 overflow-y-auto overscroll-contain">
      <FriendProfile friend={friend} onMessage={onBack} onBack={onBack}/>
    </section>
  );
}
