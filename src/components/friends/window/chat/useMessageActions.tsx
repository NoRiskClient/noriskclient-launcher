import { useCallback, useRef, useState, type MouseEvent, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import { useFriendsStore, type FriendsFriendUser } from "../../../../store/friends-store";
import type { ChatMessage } from "../../../../store/chat-store";
import { lastEditable, messageActions, type MessageActionId } from "../../../../lib/chat-messages";
import { sameUuid } from "../../../../lib/uuid";
import { translateApiError } from "../../../../utils/nrc-error-translations";
import { useConfirmDialog } from "../../../../hooks/useConfirmDialog";
import { toast } from "../../../ui/GlobalToaster";
import { useActionMenu } from "../../../ui/useActionMenu";
import { useReportFlow } from "../../../moderation/useReportFlow";
import { Popover } from "../Popover";
import { useFriendActions } from "../useFriendActions";
import { ReactionPicker } from "./MessageExtras";
import { actionItems } from "./message-action-items";
import type { ChatMessages } from "./useChatMessages";

const PICKER_WIDTH = 232;

interface Picker {
  messageId: string;
  anchor: RefObject<HTMLElement>;
}

export function useMessageActions(
  friend: FriendsFriendUser,
  { messages, capabilities, edit, remove, toggleReaction }: ChatMessages,
  findRow: (messageId: string) => HTMLElement | null,
) {
  const { t } = useTranslation();
  const me = useFriendsStore((s) => s.currentUser?.uuid);
  const { report, reportSheet } = useReportFlow();
  const { copy } = useFriendActions();
  const { confirm, confirmDialog } = useConfirmDialog();
  const menu = useActionMenu();
  const [replyId, setReplyId] = useState<string | null>(null);
  const [editId, setEditId] = useState<string | null>(null);
  const [picker, setPicker] = useState<Picker | null>(null);

  const existing = (id: string | undefined | null) => messages.find((m) => m.id === id && !m.deleted) ?? null;
  const picking = existing(picker?.messageId);

  const attempt = async (action: () => Promise<void>, failedKey: string): Promise<boolean> => {
    try {
      await action();
      return true;
    } catch (e) {
      toast.error(translateApiError(e, t(failedKey)));
      return false;
    }
  };

  const openPicker = (messageId: string) => {
    const row = findRow(messageId);
    setPicker({ messageId, anchor: { current: row?.querySelector<HTMLElement>(".fw-message-bar") ?? row } });
  };

  const confirmDelete = async (message: ChatMessage) => {
    const confirmed = await confirm({
      title: t("chat.delete_title"),
      message: t("chat.delete_body"),
      confirmText: t("common.delete"),
      cancelText: t("common.cancel"),
      type: "danger",
      icon: "solar:trash-bin-trash-bold",
    });
    if (confirmed) await attempt(() => remove(message.id), "chat.delete_failed");
  };

  const run = (id: MessageActionId, message: ChatMessage) => {
    switch (id) {
      case "reply":
        setEditId(null);
        return setReplyId(message.id);
      case "react":
        return openPicker(message.id);
      case "copy":
        return void copy(message.content);
      case "edit":
        return setEditId(message.id);
      case "delete":
        return void confirmDelete(message);
      case "report":
        return report({ kind: "message", accused: message.senderId, name: friend.username, messageId: message.id });
    }
  };

  const react = (message: ChatMessage, emoji: string) =>
    void attempt(() => toggleReaction(message, emoji), "chat.react_failed");

  const openMenu = (message: ChatMessage, event?: MouseEvent) => {
    const actions = messageActions(message, sameUuid(message.senderId, me), capabilities.actions);
    menu.open(t("moderation.more_options"), actionItems(actions, t, (id) => run(id, message)), event);
  };

  const latest = useRef({ run, react, openMenu });
  latest.current = { run, react, openMenu };

  return {
    attempt,
    replying: existing(replyId),
    editing: existing(editId),
    cancelReply: () => setReplyId(null),
    cancelEdit: () => setEditId(null),
    finishReply: (id: string | undefined) => setReplyId((current) => (current === id ? null : current)),
    editLast: () => {
      const message = capabilities.actions ? lastEditable(messages, me) : undefined;
      if (message) setEditId(message.id);
      return !!message;
    },
    saveEdit: async (message: ChatMessage, content: string) => {
      const saved = content === message.content || (await attempt(() => edit(message.id, content), "chat.edit_failed"));
      if (saved) setEditId((current) => (current === message.id ? null : current));
    },
    onAction: useCallback((id: MessageActionId, message: ChatMessage) => latest.current.run(id, message), []),
    onReact: useCallback((message: ChatMessage, emoji: string) => latest.current.react(message, emoji), []),
    onMenu: useCallback((message: ChatMessage, event?: MouseEvent) => latest.current.openMenu(message, event), []),
    overlays: (
      <>
        {picker && picking && (
          <Popover
            open
            onClose={() => setPicker(null)}
            anchorRef={picker.anchor}
            width={PICKER_WIDTH}
            side="top"
            align={sameUuid(picking.senderId, me) ? "end" : "start"}
          >
            <ReactionPicker
              message={picking}
              me={me}
              onPick={(emoji) => {
                setPicker(null);
                react(picking, emoji);
              }}
            />
          </Popover>
        )}
        {menu.element}
        {reportSheet}
        {confirmDialog}
      </>
    ),
  };
}
