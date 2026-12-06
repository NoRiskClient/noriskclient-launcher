import { type RefObject } from "react";
import { useTranslation } from "react-i18next";
import { useFriendsStore } from "../../store/friends-store";
import { useVoiceStore } from "../../store/voice-store";
import { inviteCandidates, type CallView } from "../../lib/voice-call";
import { menuItemClasses } from "../ui/design-system";
import { cn } from "../../lib/utils";
import { Popover } from "../friends/window/Popover";
import { PlayerAvatar } from "../friends/window/PlayerAvatar";

export function InviteMenu({ call, open, onClose, anchorRef }: { call: CallView; open: boolean; onClose: () => void; anchorRef: RefObject<HTMLElement> }) {
  const { t } = useTranslation();
  const friends = useFriendsStore((s) => s.friends);
  const invite = useVoiceStore((s) => s.invite);
  const free = new Set(inviteCandidates(call, friends.map((f) => f.uuid)));
  const candidates = friends.filter((f) => free.has(f.uuid));

  return (
    <Popover open={open} onClose={onClose} anchorRef={anchorRef} width={240} side="top" align="start">
      <div className="fw-label px-2.5 pb-1 pt-1.5">{t("voice.invite_title")}</div>
      <div role="menu" className="max-h-64 overflow-y-auto">
        {candidates.length === 0 && <div className="fw-meta fw-faint px-2.5 py-2">{t("voice.invite_empty")}</div>}
        {candidates.map((friend) => (
          <button
            key={friend.uuid}
            type="button"
            role="menuitem"
            className={cn(menuItemClasses(true), "rounded text-white/80 hover:bg-white/5 hover:text-white")}
            onClick={() => {
              void invite([friend.uuid]);
              onClose();
            }}
          >
            <PlayerAvatar uuid={friend.uuid} name={friend.username} size={20} />
            <span className="min-w-0 flex-1 truncate">{friend.username}</span>
          </button>
        ))}
      </div>
    </Popover>
  );
}
