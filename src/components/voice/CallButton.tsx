import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { useVoiceStore } from "../../store/voice-store";
import { isMobile } from "../../lib/platform";
import { Tooltip } from "../ui/Tooltip";
import { useFriendCall, useFriendChatId } from "./hooks";

export function CallButton({ friendUuid, name }: { friendUuid: string; name: string }) {
  const { t } = useTranslation();
  const chatId = useFriendChatId(friendUuid);
  const call = useFriendCall(friendUuid);
  const online = useVoiceStore((s) => s.online);
  const enabled = useVoiceStore((s) => s.view.enabled);
  const { callChat, callFriend, join } = useVoiceStore.getState();
  if (isMobile || !enabled || call?.joined) return null;
  const ongoing = call && call.members.length > 0;
  const label = !online ? t("voice.offline") : ongoing ? t("voice.join") : t("voice.call", { name });
  const start = () => {
    if (ongoing) return join(call.group);
    return chatId ? callChat(chatId, friendUuid) : callFriend(friendUuid);
  };

  return (
    <Tooltip content={label} position="bottom">
      <button type="button" className="fw-icon-btn" onClick={() => void start()} aria-label={label} disabled={!online}>
        <Icon icon={ongoing ? "solar:phone-calling-bold" : "solar:phone-bold"} className="h-4 w-4" />
      </button>
    </Tooltip>
  );
}
