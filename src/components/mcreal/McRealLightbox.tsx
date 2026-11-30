import { createPortal } from "react-dom";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import type { McRealImageSlot, McRealPost } from "../../types/mcreal";
import { useMcRealImage } from "./useMcRealImage";

export function McRealLightbox({ post, slot, onClose }: { post: McRealPost; slot: McRealImageSlot; onClose: () => void }) {
  const { t } = useTranslation();
  const image = useMcRealImage(post.id, slot, true);

  return createPortal(
    <div className="fixed inset-0 z-[960] flex items-center justify-center bg-black/95" onClick={onClose}>
      {image.url && <img src={image.url} alt="" className="max-h-full max-w-full object-contain" draggable={false} />}
      <button
        type="button"
        className="absolute right-4 text-white/80 pt-[env(safe-area-inset-top)]"
        style={{ top: 12 }}
        onClick={onClose}
        aria-label={t("common.close")}
      >
        <Icon icon="solar:close-circle-bold" className="h-9 w-9" />
      </button>
    </div>,
    document.body,
  );
}
