import { useCallback } from "react";

import { ShareModal, type ShareSubject } from "../components/share/ShareModal";
import { getShareChoices, type ShareTarget } from "../services/share-service";
import { ABOVE_IMAGE_VIEWER, useGlobalModalStore } from "./useGlobalModal";
import { useShareUpload } from "./useShareUpload";

const SHARE_MODAL_ID = "share-media";

export function useShareDialog() {
  const { share, isSharing } = useShareUpload();
  const openModal = useGlobalModalStore((state) => state.openModal);
  const closeModal = useGlobalModalStore((state) => state.closeModal);

  const openShare = useCallback(
    async (target: ShareTarget, subject: ShareSubject) => {
      if (isSharing(target.path)) return;
      const choices = await getShareChoices().catch(() => null);
      const close = () => closeModal(SHARE_MODAL_ID);
      openModal(
        SHARE_MODAL_ID,
        <ShareModal
          key={target.path}
          subject={subject}
          choices={choices}
          onClose={close}
          onShare={(options) => {
            close();
            void share(target, options);
          }}
        />,
        ABOVE_IMAGE_VIEWER,
      );
    },
    [isSharing, share, openModal, closeModal],
  );

  return { openShare, isSharing };
}
