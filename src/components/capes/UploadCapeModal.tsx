import { useState, useEffect } from "react";
import { useTranslation } from "react-i18next";
import { Modal } from "../ui/Modal";
import { SkinRenderer } from "@noriskclient/nrc-skin-renderer/react";
import { WebGLBoundary } from "../WebGLBoundary";
import { CapeImage } from "./CapeImage";
import { Button } from "../ui/buttons/Button";
import { IconButton } from "../ui/buttons/IconButton";
import { Icon } from "@iconify/react";
import { uploadCape } from "../../services/cape-service";
import { humanizeTimestamps } from "../../utils/time-utils";
import { toast } from "react-hot-toast";

interface ImageSize {
  width: number;
  height: number;
}

const FULL_CAPE_SIZE: ImageSize = { width: 512, height: 256 };
const CAPE_ONLY_SIZE: ImageSize = { width: 176, height: 136 };

const isSameSize = (a: ImageSize, b: ImageSize) => a.width === b.width && a.height === b.height;

const formatSize = ({ width, height }: ImageSize) => `${width}x${height}`;

const padCapeToPreviewSize = (imageUrl: string, onSize: (size: ImageSize) => void): Promise<string> => {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.crossOrigin = 'anonymous';
    img.onload = () => {
      const size = { width: img.naturalWidth, height: img.naturalHeight };
      onSize(size);
      if (isSameSize(size, FULL_CAPE_SIZE)) {
        resolve(imageUrl);
        return;
      }
      const canvas = document.createElement('canvas');
      const ctx = canvas.getContext('2d');
      if (!ctx) { reject(new Error('Could not get canvas context')); return; }
      canvas.width = FULL_CAPE_SIZE.width;
      canvas.height = FULL_CAPE_SIZE.height;
      ctx.imageSmoothingEnabled = false;
      ctx.drawImage(img, 0, 0);
      resolve(canvas.toDataURL('image/png'));
    };
    img.onerror = () => reject(new Error('Failed to load image'));
    img.src = imageUrl;
  });
};

interface UploadCapeModalProps {
  previewImageUrl: string;
  previewImagePath: string;
  formatErrorMessage: (error: unknown) => string;
  isWarningMessage: (error: unknown) => boolean;
  onCancelUpload: () => void;
}

export function UploadCapeModal({
  previewImageUrl,
  previewImagePath,
  formatErrorMessage,
  isWarningMessage,
  onCancelUpload
}: UploadCapeModalProps) {
  const { t } = useTranslation();
  const [paddedPreviewUrl, setPaddedPreviewUrl] = useState<string | null>(null);
  const [imageSize, setImageSize] = useState<ImageSize | null>(null);
  const isCapeOnly = imageSize !== null && !isSameSize(imageSize, FULL_CAPE_SIZE);
  const hasUnusualSize = isCapeOnly && !isSameSize(imageSize, CAPE_ONLY_SIZE);

  useEffect(() => {
    padCapeToPreviewSize(previewImageUrl, setImageSize)
      .then(setPaddedPreviewUrl)
      .catch(() => setPaddedPreviewUrl(previewImageUrl));
  }, [previewImageUrl]);
  const [uploadError, setUploadError] = useState<string | null>(null);
  const [uploadWarning, setUploadWarning] = useState<string | null>(null);
  const [isUploading, setIsUploading] = useState(false);
  const [showElytraPreview, setShowElytraPreview] = useState(false);

  const handleConfirmUpload = async () => {
    setIsUploading(true);
    setUploadError(null);
    setUploadWarning(null);

    try {
      await uploadCape(previewImagePath);

      toast.success(t('capes.capeUploadedSuccess'));

      onCancelUpload(); // Close modal on success
    } catch (err: any) {
      console.error("Error uploading cape:", err);
      const formattedError = humanizeTimestamps(formatErrorMessage(err));

      if (isWarningMessage(err)) {
        setUploadWarning(formattedError);
        setUploadError(null);
      } else {
        setUploadError(formattedError);
        setUploadWarning(null);
      }
    } finally {
      setIsUploading(false);
    }
  };

  return (
    <Modal
      title={t('capes.previewAndUploadCape')}
      onClose={onCancelUpload}
      closeOnClickOutside={true}
      width="md"
      variant="flat"
    >
      <div className="p-4">
        <p className="text-white/80 mb-4 text-center font-minecraft">
          {uploadError ? t('capes.failedToUploadCape') : uploadWarning ? t('capes.capeSubmittedForReview') : t('capes.doesThisLookCorrect')}
        </p>
        {uploadError && (
          <div className="mb-4 p-3 bg-red-900/20 border border-red-500/50 rounded-md">
            <p className="text-red-400 text-sm font-minecraft text-center">
              {uploadError}
            </p>
          </div>
        )}
        {uploadWarning && (
          <div className="mb-4 p-3 bg-yellow-900/20 border border-yellow-500/50 rounded-md">
            <p className="text-yellow-400 text-sm font-minecraft text-center">
              {uploadWarning}
            </p>
            <p className="text-yellow-300/70 text-xs font-minecraft text-center mt-2">
              {t('capes.reviewsCanTake24Hours')}
            </p>
          </div>
        )}
        {hasUnusualSize && (
          <div className="mb-4 p-3 bg-yellow-900/20 border border-yellow-500/50 rounded-md">
            <p className="text-yellow-400 text-sm font-minecraft text-center">
              {t('capes.unusualSizeHint', {
                size: formatSize(imageSize),
                capeOnlySize: formatSize(CAPE_ONLY_SIZE),
                fullSize: formatSize(FULL_CAPE_SIZE),
              })}
            </p>
          </div>
        )}
        <div className="relative flex justify-center items-center mb-6 p-2 rounded-md aspect-[10/16] max-w-[200px] mx-auto">
          <WebGLBoundary
            label="cape upload preview"
            fallback={
              <CapeImage
                imageUrl={paddedPreviewUrl || previewImageUrl}
                part="back"
                width={160}
              />
            }
          >
            <SkinRenderer
              textureUrl={null}
              cape={{
                texture: paddedPreviewUrl || previewImageUrl,
                elytra: showElytraPreview,
              }}
              rotation={Math.PI}
              draggable
              zoom={1.5}
              fps={30}
              className="w-full h-full"
            />
          </WebGLBoundary>
          {!isCapeOnly && (
            <IconButton
              onClick={() => setShowElytraPreview(!showElytraPreview)}
              variant="ghost"
              size="sm"
              className="absolute top-2 right-2 z-10"
              icon={
                <Icon
                  icon={
                    showElytraPreview
                      ? "ph:airplane-tilt-fill"
                      : "ph:airplane-tilt-duotone"
                  }
                  className="w-5 h-5"
                />
              }
              title={showElytraPreview ? t('capes.showAsCape') : t('capes.showAsElytra')}
            />
          )}
        </div>
        <div className="flex justify-center gap-4">
          <Button
            onClick={handleConfirmUpload}
            variant="flat"
            disabled={isUploading || !!uploadError || !!uploadWarning}
            size="lg"
          >
            {isUploading ? t('capes.uploading') : t('capes.uploadCape')}
          </Button>
          <Button
            onClick={onCancelUpload}
            variant="flat-secondary"
            disabled={isUploading}
            size="lg"
          >
            {t('common.cancel')}
          </Button>
        </div>
      </div>
    </Modal>
  );
}
