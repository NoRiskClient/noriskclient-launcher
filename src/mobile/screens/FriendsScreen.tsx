import { useState } from "react";
import { useTranslation } from "react-i18next";
import {
  FriendsDetail,
  FriendsUnavailable,
  useFriendRequests,
  useFriendsUnavailableReason,
} from "../../components/friends/window/FriendsPanel";
import { AddFriendForm } from "../../components/friends/window/AddFriendForm";
import { MessengerHome } from "./friends/MessengerHome";
import { MobileSheet } from "../MobileSheet";

interface FriendsScreenProps {
  refreshing: boolean;
  onRetry: () => void;
  bottomInset: string;
}

export function FriendsScreen({ refreshing, onRetry, bottomInset }: FriendsScreenProps) {
  const { t } = useTranslation();
  const { incoming } = useFriendRequests();
  const unavailableReason = useFriendsUnavailableReason(refreshing);
  const [addingFriend, setAddingFriend] = useState(false);

  return (
    <div
      className="fw-root relative flex h-full flex-col overflow-hidden !border-0 !bg-transparent !bg-none pt-[env(safe-area-inset-top)]"
      style={{ paddingBottom: bottomInset }}
    >
      {unavailableReason ? (
        <FriendsUnavailable message={unavailableReason} onRetry={onRetry} />
      ) : (
        <FriendsDetail
          fallback={<MessengerHome incomingRequests={incoming.length} onAddFriend={() => setAddingFriend(true)} />}
        />
      )}
      {addingFriend && (
        <MobileSheet title={t("mobile.friends.add")} onClose={() => setAddingFriend(false)}>
          <AddFriendForm autoFocus />
        </MobileSheet>
      )}
    </div>
  );
}
