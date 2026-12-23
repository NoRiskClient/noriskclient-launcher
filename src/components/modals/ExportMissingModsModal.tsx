import { useTranslation } from "react-i18next";
import { Icon } from "@iconify/react";
import { Modal } from "../ui/Modal";
import { Button } from "../ui/buttons/Button";
import type { MissingMod } from "../../types/profile";

interface ExportMissingModsModalProps {
  missingMods: MissingMod[];
  onExportAnyway: () => void;
  onRetry: () => void;
  onClose: () => void;
}

export function ExportMissingModsModal({
  missingMods,
  onExportAnyway,
  onRetry,
  onClose,
}: ExportMissingModsModalProps) {
  const { t } = useTranslation();

  const footer = (
    <div className="flex flex-wrap justify-end gap-3">
      <Button variant="secondary" onClick={onClose} size="md">
        {t("common.cancel")}
      </Button>
      <Button
        variant="secondary"
        onClick={onExportAnyway}
        size="md"
        icon={<Icon icon="solar:export-bold" className="h-5 w-5" />}
      >
        {t("export.missing_mods.export_anyway")}
      </Button>
      <Button
        onClick={onRetry}
        size="md"
        icon={<Icon icon="solar:refresh-bold" className="h-5 w-5" />}
      >
        {t("export.missing_mods.retry")}
      </Button>
    </div>
  );

  return (
    <Modal
      title={t("export.missing_mods.title")}
      titleIcon={<Icon icon="solar:danger-triangle-bold" className="h-6 w-6" />}
      onClose={onClose}
      width="lg"
      footer={footer}
    >
      <div className="space-y-4 p-6">
        <p className="font-minecraft text-base leading-snug text-white/90">
          {t("export.missing_mods.message", { count: missingMods.length })}
        </p>
        <ul className="custom-scrollbar max-h-60 space-y-2 overflow-y-auto rounded-lg border border-white/10 bg-black/20 p-3">
          {missingMods.map(({ name, file_name }, index) => (
            <li key={index} className="break-words font-minecraft text-base leading-snug text-white">
              {name}
              {file_name && file_name !== name && (
                <span className="block text-sm text-white/50">{file_name}</span>
              )}
            </li>
          ))}
        </ul>
      </div>
    </Modal>
  );
}
