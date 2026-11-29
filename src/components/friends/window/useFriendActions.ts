import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useFriendsStore, type FriendsFriendUser } from "../../../store/friends-store";
import { toast } from "../../ui/GlobalToaster";
import { translateApiError } from "../../../utils/nrc-error-translations";

export function useFriendActions() {
  const { t } = useTranslation();
  const togglePingAction = useFriendsStore((s) => s.togglePing);
  const removeFriendAction = useFriendsStore((s) => s.removeFriend);
  const [busy, setBusy] = useState(false);

  const run = async (action: () => Promise<void>) => {
    setBusy(true);
    try {
      await action();
    } catch (e) {
      toast.error(translateApiError(e));
    } finally {
      setBusy(false);
    }
  };

  const togglePing = (friend: FriendsFriendUser) =>
    run(async () => {
      const enabled = await togglePingAction(friend.username);
      toast.info(t(enabled ? "friends.ping_on" : "friends.ping_off", { name: friend.username }));
    });

  const remove = (friend: FriendsFriendUser) =>
    run(async () => {
      await removeFriendAction(friend.username, friend.uuid);
      toast.success(t("friends.removed", { name: friend.username }));
    });

  const copy = (text: string) =>
    navigator.clipboard.writeText(text).then(
      () => toast.success(t("friends.copied")),
      () => toast.error(t("friends.copy_failed")),
    );

  return { busy, togglePing, remove, copy };
}
