import { useEffect, useRef, useState } from "react";
import { Icon } from "@iconify/react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { toast } from "react-hot-toast";
import { useTranslation } from "react-i18next";
import { Tooltip } from "../ui/Tooltip";
import { ImageViewer, ImageViewerAction, type ImageSize } from "../ui/ImageViewer";
import type { ScreenshotInfo } from "../../types/profile";
import { copyScreenshotImage, revealScreenshot } from "../../utils/screenshot-actions";
import { getImageThumbnail } from "../../services/tauri-service";
import { formatRelativeTime } from "../../utils/format-relative-time";
import { parseErrorMessage } from "../../utils/error-utils";

const PLACEHOLDER_SIZE = 512;

interface ProfileScreenshotModalProps {
  isOpen: boolean;
  onClose: () => void;
  screenshot: ScreenshotInfo | null;
  sharing: boolean;
  onShare: () => void;
  onDelete: () => void;
  onRename: (name: string) => Promise<void>;
  position?: { index: number; total: number };
  onNavigate?: (delta: -1 | 1) => void;
}

export function ProfileScreenshotModal({
  isOpen,
  onClose,
  screenshot,
  sharing,
  onShare,
  onDelete,
  onRename,
  position,
  onNavigate,
}: ProfileScreenshotModalProps) {
  const { t } = useTranslation();
  const [placeholder, setPlaceholder] = useState<string | null>(null);
  const [size, setSize] = useState<ImageSize | null>(null);
  const [copying, setCopying] = useState(false);
  const path = isOpen ? screenshot?.path : undefined;
  const stem = screenshot ? screenshot.filename.replace(/\.[^.]+$/, "") : "";
  const [draftName, setDraftName] = useState(stem);
  const nameInput = useRef<HTMLInputElement>(null);

  useEffect(() => setDraftName(stem), [stem]);

  useEffect(() => {
    setPlaceholder(null);
    setSize(null);
    if (!path) return;
    let current = true;
    getImageThumbnail(path, PLACEHOLDER_SIZE)
      .then((thumbnail) => current && setPlaceholder(convertFileSrc(thumbnail)))
      .catch(() => {});
    return () => {
      current = false;
    };
  }, [path]);

  if (!isOpen || !screenshot) return null;

  const copy = async () => {
    if (copying) return;
    setCopying(true);
    try {
      await copyScreenshotImage(screenshot.path, t);
    } finally {
      setCopying(false);
    }
  };

  const commitName = async () => {
    const name = draftName.trim();
    if (!name || name === stem) {
      setDraftName(stem);
      return;
    }
    try {
      await onRename(name);
    } catch (err) {
      toast.error(parseErrorMessage(err));
      setDraftName(stem);
    }
  };

  const details = [formatRelativeTime(screenshot.modified), size && `${size.width} × ${size.height}`].filter(Boolean).join(" · ");

  return (
    <ImageViewer
      src={convertFileSrc(screenshot.path)}
      placeholder={placeholder}
      onClose={onClose}
      position={position}
      onNavigate={onNavigate}
      onSize={setSize}
      subtitle={details}
      title={
        <>
          <input
            ref={nameInput}
            value={draftName}
            onChange={(e) => setDraftName(e.target.value)}
            onBlur={() => void commitName()}
            onKeyDown={(e) => {
              if (e.key === "Enter") e.currentTarget.blur();
              if (e.key === "Escape") {
                e.stopPropagation();
                setDraftName(stem);
                e.currentTarget.blur();
              }
            }}
            spellCheck={false}
            title={t("screenshots.rename")}
            size={Math.max(draftName.length, 1)}
            className="min-w-0 max-w-[28rem] -mx-1 px-1 rounded-sm bg-transparent hover:bg-white/5 focus:bg-white/10 text-sm text-white outline-none select-text transition-colors"
          />
          <Tooltip content={t("screenshots.rename")} position="bottom">
            <button
              onClick={() => nameInput.current?.select()}
              className="w-6 h-6 rounded flex items-center justify-center text-white/40 hover:text-white hover:bg-white/10 transition-colors"
            >
              <Icon icon="solar:pen-bold" className="w-3.5 h-3.5" />
            </button>
          </Tooltip>
        </>
      }
      actions={
        <>
          <ImageViewerAction label={t("screenshots.share")} icon="solar:cloud-upload-bold" onClick={onShare} busy={sharing} />
          <ImageViewerAction label={t("screenshots.copy_image")} icon="solar:copy-bold" onClick={copy} busy={copying} />
          <ImageViewerAction
            label={t("clips.gallery.reveal")}
            icon="solar:folder-open-bold"
            onClick={() => void revealScreenshot(screenshot.path, t)}
          />
          <ImageViewerAction label={t("clips.gallery.delete")} icon="solar:trash-bin-trash-bold" onClick={onDelete} danger />
        </>
      }
    />
  );
}
