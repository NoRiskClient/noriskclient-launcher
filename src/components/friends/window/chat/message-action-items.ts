import type { TFunction } from "i18next";
import type { MessageActionId } from "../../../../lib/chat-messages";
import type { ActionMenuItem } from "../../../ui/useActionMenu";

type ActionLook = Pick<ActionMenuItem, "label" | "icon" | "destructive" | "separator">;

const LOOKS: Record<MessageActionId, ActionLook> = {
  reply: { label: "chat.reply", icon: "solar:reply-bold" },
  react: { label: "chat.react", icon: "solar:emoji-funny-circle-bold" },
  copy: { label: "moderation.copy_text", icon: "solar:copy-bold" },
  edit: { label: "chat.edit", icon: "solar:pen-bold" },
  delete: { label: "common.delete", icon: "solar:trash-bin-trash-bold", destructive: true, separator: true },
  report: { label: "moderation.report_message_title", icon: "solar:flag-bold", destructive: true, separator: true },
};

export function actionItems(ids: MessageActionId[], t: TFunction, run: (id: MessageActionId) => void): ActionMenuItem[] {
  return ids.map((id) => ({ ...LOOKS[id], id, label: t(LOOKS[id].label), onClick: () => run(id) }));
}
