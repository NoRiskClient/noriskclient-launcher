import { useRef, useState, type MouseEvent, type RefObject } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { useFriendsStore } from "../../store/friends-store";
import { useVoiceStore } from "../../store/voice-store";
import { peerVoice } from "../../lib/voice-call";
import { sameUuid } from "../../lib/uuid";
import { cn } from "../../lib/utils";
import { menuItemClasses, menuSeparatorClasses } from "../ui/design-system";
import { RangeSlider } from "../ui/RangeSlider";
import { Popover } from "../friends/window/Popover";
import { FriendProfileOverlay } from "../friends/window/profile/FriendProfileOverlay";
import { useFriendActions } from "../friends/window/useFriendActions";

const ITEM = cn(menuItemClasses(true), "rounded text-white/80 hover:bg-white/5 hover:text-white");

export function usePeerVoice(uuid: string) {
  return useVoiceStore((s) => peerVoice(s.peerVoices, uuid));
}

export function usePeerMenu<T extends HTMLElement>(uuid: string, enabled: boolean) {
  const ref = useRef<T>(null);
  const [open, setOpen] = useState(false);
  const onContextMenu = enabled
    ? (event: MouseEvent) => {
        event.preventDefault();
        setOpen(true);
      }
    : undefined;
  const menu = enabled && <PeerMenu uuid={uuid} anchorRef={ref} open={open} onClose={() => setOpen(false)} />;
  return { ref, onContextMenu, menu };
}

interface PeerMenuProps {
  uuid: string;
  anchorRef: RefObject<HTMLElement>;
  open: boolean;
  onClose: () => void;
}

export function PeerMenu({ uuid, anchorRef, open, onClose }: PeerMenuProps) {
  const { t } = useTranslation();
  const voice = usePeerVoice(uuid);
  const setPeerVoice = useVoiceStore((s) => s.setPeerVoice);
  const friend = useFriendsStore((s) => s.friends.find((f) => sameUuid(f.uuid, uuid)));
  const openChat = useFriendsStore((s) => s.openChat);
  const { copy } = useFriendActions();
  const [profileOpen, setProfileOpen] = useState(false);

  const act = (action: () => void) => () => {
    onClose();
    action();
  };

  return (
    <>
      <Popover open={open} onClose={onClose} anchorRef={anchorRef} width={240}>
        <div role="menu">
          <div className="px-2.5 pb-1 pt-1.5">
            <RangeSlider
              label={t("voice.peer.volume")}
              value={voice.volume}
              min={0}
              max={200}
              step={5}
              unit="%"
              showValue
              disabled={voice.muted}
              onChange={(volume) => setPeerVoice(uuid, { ...voice, volume }, false)}
              onChangeEnd={(volume) => setPeerVoice(uuid, { ...voice, volume }, true)}
            />
          </div>
          <button type="button" role="menuitemcheckbox" aria-checked={voice.muted} className={ITEM} onClick={() => setPeerVoice(uuid, { ...voice, muted: !voice.muted }, true)}>
            <Icon icon="solar:volume-cross-bold" className="h-3.5 w-3.5" />
            <span className="flex-1">{t("voice.peer.mute_for_me")}</span>
            {voice.muted && <Icon icon="solar:check-circle-linear" className="fw-accent h-3.5 w-3.5" />}
          </button>
          <div className={menuSeparatorClasses(true)} />
          {friend && (
            <>
              <button type="button" role="menuitem" className={ITEM} onClick={act(() => setProfileOpen(true))}>
                <Icon icon="solar:user-circle-bold" className="h-3.5 w-3.5" />
                <span className="flex-1">{t("voice.peer.profile")}</span>
              </button>
              <button type="button" role="menuitem" className={ITEM} onClick={act(() => openChat(friend))}>
                <Icon icon="solar:chat-line-bold" className="h-3.5 w-3.5" />
                <span className="flex-1">{t("friends.menu.open_chat")}</span>
              </button>
            </>
          )}
          <button type="button" role="menuitem" className={ITEM} onClick={act(() => void copy(uuid))}>
            <Icon icon="solar:hashtag-bold" className="h-3.5 w-3.5" />
            <span className="flex-1">{t("friends.menu.copy_uuid")}</span>
          </button>
        </div>
      </Popover>
      {profileOpen && friend && <FriendProfileOverlay friend={friend} onClose={() => setProfileOpen(false)} />}
    </>
  );
}
