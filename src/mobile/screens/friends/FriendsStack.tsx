import { useEffect, useState, type ReactNode } from "react";
import { useFriendsStore, type FriendsFriendUser, type FriendsView } from "../../../store/friends-store";
import { ChatView } from "../../../components/friends/window/chat/ChatView";
import { RequestsView } from "../../../components/friends/window/RequestsView";
import { useFriendRequests } from "../../../components/friends/window/FriendsPanel";
import { MobileStack } from "../../MobileStack";

interface Shown {
  view: Exclude<FriendsView, null>;
  friend: FriendsFriendUser | null;
}

export function FriendsStack({ home }: { home: ReactNode }) {
  const activeView = useFriendsStore((s) => s.activeView);
  const activeChatFriend = useFriendsStore((s) => s.activeChatFriend);
  const openView = useFriendsStore((s) => s.openView);
  const { incoming, outgoing } = useFriendRequests();
  const [shown, setShown] = useState<Shown | null>(null);

  useEffect(() => {
    if (activeView) setShown({ view: activeView, friend: activeChatFriend });
  }, [activeView, activeChatFriend]);

  return (
    <MobileStack open={!!activeView} base={home} onClose={() => openView(null)} topStyle={{ paddingBottom: "env(safe-area-inset-bottom)" }}>
      {shown?.view === "chat" && shown.friend ? (
        <ChatView key={shown.friend.uuid} friend={shown.friend} />
      ) : shown?.view === "requests" ? (
        <RequestsView incoming={incoming} outgoing={outgoing} />
      ) : null}
    </MobileStack>
  );
}
