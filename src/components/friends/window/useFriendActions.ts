import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useFriendsStore, type FriendsFriendUser } from "../../../store/friends-store";
import { toast } from "../../ui/GlobalToaster";
import { translateApiError } from "../../../utils/nrc-error-translations";
import { useConfirmDialog } from "../../../hooks/useConfirmDialog";
import { openChatWindow } from "../../../services/friends-window-service";

export function useFriendActions() {
  const { t } = useTranslation();
  const togglePingAction = useFriendsStore((s) => s.togglePing);
  const removeFriendAction = useFriendsStore((s) => s.removeFriend);
  const [busy, setBusy] = useState(false);
  const { confirm, confirmDialog } = useConfirmDialog();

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

  const remove = async (friend: FriendsFriendUser) => {
    const confirmed = await confirm({
      title: t("friends.remove_title", { name: friend.username }),
      message: t("friends.remove_body"),
      confirmText: t("friends.remove_action"),
      cancelText: t("common.cancel"),
      type: "danger",
      icon: "solar:user-minus-bold",
    });
    if (!confirmed) return;
    await run(async () => {
      await removeFriendAction(friend.username, friend.uuid);
      toast.success(t("friends.removed", { name: friend.username }));
    });
  };

  const copy = (text: string) =>
    navigator.clipboard.writeText(text).then(
      () => toast.success(t("friends.copied")),
      () => toast.error(t("friends.copy_failed")),
    );

  const popOut = (friend: FriendsFriendUser) =>
    openChatWindow(friend.uuid).catch((e) => toast.error(translateApiError(e)));

  return { busy, togglePing, remove, copy, popOut, confirmDialog };
}
