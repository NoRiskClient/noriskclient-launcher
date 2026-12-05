import { createPortal } from "react-dom";
import type { FriendsFriendUser } from "../../../../store/friends-store";
import { Modal } from "../../../ui/Modal";
import { PlayerAvatar } from "../PlayerAvatar";
import { FriendProfile } from "./FriendProfile";

interface FriendProfileOverlayProps {
  friend: FriendsFriendUser;
  onClose: () => void;
}

export function FriendProfileOverlay({ friend, onClose }: FriendProfileOverlayProps) {
  return createPortal(
    <Modal
      title={friend.username}
      titleIcon={<PlayerAvatar uuid={friend.uuid} name={friend.username} size={24} />}
      onClose={onClose}
      width="xl"
      className="select-none"
      contentClassName="h-[min(560px,70vh)] flex-none !p-0 overflow-hidden"
    >
      <FriendProfile friend={friend} onMessage={onClose} wide />
    </Modal>,
    document.querySelector(".fw-root") ?? document.body,
  );
}
