import { useFriendRequests, useFriendsUnavailableReason } from "../../components/friends/window/FriendsPanel";
import { ConnectionLine } from "../../components/friends/window/ConnectionLine";
import { FriendsUnavailable } from "../../components/friends/window/FriendsUnavailable";
import { MessengerHome } from "./friends/MessengerHome";
import { FriendsStack } from "./friends/FriendsStack";

interface FriendsScreenProps {
  refreshing: boolean;
  onRetry: () => void;
}

export function FriendsScreen({ refreshing, onRetry }: FriendsScreenProps) {
  const { incoming } = useFriendRequests();
  const unavailableReason = useFriendsUnavailableReason(refreshing);

  return (
    <div
      className="fw-root relative flex h-full flex-col overflow-hidden !border-0 !bg-transparent !bg-none pt-[env(safe-area-inset-top)]"
    >
      {unavailableReason ? (
        <FriendsUnavailable message={unavailableReason} onRetry={onRetry} />
      ) : (
        <>
          <ConnectionLine />
          <div className="relative min-h-0 flex-1">
            <FriendsStack home={<MessengerHome incomingRequests={incoming.length} />} />
          </div>
        </>
      )}
    </div>
  );
}
