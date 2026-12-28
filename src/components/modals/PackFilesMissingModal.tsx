import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { Modal } from "../ui/Modal";
import { Button } from "../ui/buttons/Button";

interface PackFilesMissingModalProps {
  files: string[];
  onClose: () => void;
  onRetry: () => void;
  onStartAnyway: () => void;
}

export function PackFilesMissingModal({ files, onClose, onRetry, onStartAnyway }: PackFilesMissingModalProps) {
  const { t } = useTranslation();

  return (
    <Modal
      title={t("launch.pack_files_missing.headline")}
      titleIcon={<Icon icon="solar:cloud-cross-bold" className="w-5 h-5" />}
      onClose={onClose}
      width="sm"
    >
      <div className="p-6 flex flex-col items-center text-center font-minecraft">
        <p className="w-full max-h-24 overflow-y-auto custom-scrollbar break-words text-sm text-white">{files.join(", ")}</p>
        <p className="mt-2 text-sm text-white/60">{t("launch.pack_files_missing.description")}</p>

        <Button
          onClick={onRetry}
          variant="default"
          size="md"
          widthClassName="w-full"
          className="mt-6"
          icon={<Icon icon="solar:refresh-bold" className="w-5 h-5" />}
        >
          {t("common.try_again")}
        </Button>
        <Button onClick={onStartAnyway} variant="secondary" size="md" widthClassName="w-full" className="mt-3">
          {t("launch.pack_files_missing.start_anyway")}
        </Button>
      </div>
    </Modal>
  );
}
