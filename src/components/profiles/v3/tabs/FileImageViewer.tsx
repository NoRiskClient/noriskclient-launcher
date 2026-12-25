import { useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";

import type { FileNode } from "../../../../types/fileSystem";
import { isPngFile } from "../../../../lib/image-files";
import { formatBytes } from "../../../../utils/format-relative-time";
import { copyScreenshotImage, revealScreenshot } from "../../../../utils/screenshot-actions";
import { ImageViewer, ImageViewerAction, type ImageSize } from "../../../ui/ImageViewer";

interface FileImageViewerProps {
  images: FileNode[];
  index: number;
  onShow: (image: FileNode) => void;
  onClose: () => void;
}

export function FileImageViewer({ images, index, onShow, onClose }: FileImageViewerProps) {
  const { t } = useTranslation();
  const image = images[index];
  const [measured, setMeasured] = useState<{ path: string; size: ImageSize } | null>(null);
  const size = measured?.path === image.path ? measured.size : null;

  return (
    <ImageViewer
      src={convertFileSrc(image.path)}
      title={<span className="truncate">{image.name}</span>}
      subtitle={[formatBytes(image.size), size && `${size.width} × ${size.height}`].filter(Boolean).join(" · ")}
      position={{ index, total: images.length }}
      onNavigate={(delta) => {
        const next = images[index + delta];
        if (next) onShow(next);
      }}
      onSize={(loaded) => setMeasured({ path: image.path, size: loaded })}
      onClose={onClose}
      actions={
        <>
          {isPngFile(image.name) && (
            <ImageViewerAction
              label={t("screenshots.copy_image")}
              icon="solar:copy-bold"
              onClick={() => void copyScreenshotImage(image.path, t)}
            />
          )}
          <ImageViewerAction
            label={t("clips.gallery.reveal")}
            icon="solar:folder-open-bold"
            onClick={() => void revealScreenshot(image.path, t)}
          />
        </>
      }
    />
  );
}
