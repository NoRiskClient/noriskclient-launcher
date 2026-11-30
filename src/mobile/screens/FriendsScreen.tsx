import {
  FriendsDetail,
  FriendsUnavailable,
  useFriendRequests,
  useFriendsUnavailableReason,
} from "../../components/friends/window/FriendsPanel";
import { MessengerHome } from "./friends/MessengerHome";

interface FriendsScreenProps {
  refreshing: boolean;
  onRetry: () => void;
  bottomInset: string;
}

export function FriendsScreen({ refreshing, onRetry, bottomInset }: FriendsScreenProps) {
  const { incoming } = useFriendRequests();
  const unavailableReason = useFriendsUnavailableReason(refreshing);

  return (
    <div
      className="fw-root relative flex h-full flex-col overflow-hidden !border-0 !bg-transparent !bg-none pt-[env(safe-area-inset-top)]"
      style={{ paddingBottom: bottomInset }}
    >
      {unavailableReason ? (
        <FriendsUnavailable message={unavailableReason} onRetry={onRetry} />
      ) : (
        <FriendsDetail
          fallback={<MessengerHome incomingRequests={incoming.length} />}
        />
      )}
    </div>
  );
}
