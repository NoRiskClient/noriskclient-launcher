import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { Modal } from "../../ui/Modal";
import { Button } from "../../ui/buttons/Button";
import { NoriskChoice, useDefaultNoriskPack } from "../NoriskChoice";

interface ProfileWizardV2NoriskStepProps {
  onClose: () => void;
  onBack: () => void;
  onChoose: (packId: string | null) => void;
  compatible: boolean;
  minecraftVersion: string;
  loader: string;
  wantsNorisk: boolean;
  onWantsNoriskChange: (wantsNorisk: boolean) => void;
}

export function ProfileWizardV2NoriskStep({ onClose, onBack, onChoose, compatible, minecraftVersion, loader, wantsNorisk, onWantsNoriskChange }: ProfileWizardV2NoriskStepProps) {
  const { t } = useTranslation();
  const { packId: defaultPackId, loading } = useDefaultNoriskPack();
  const noriskSelected = wantsNorisk && !!defaultPackId;
  const waitingForPacks = wantsNorisk && loading;

  return (
    <Modal
      title={t("profiles.wizard.nrcStepTitle")}
      onClose={onClose}
      width="lg"
      footer={
        <div className="flex items-center justify-between">
          <Button
            variant="secondary"
            onClick={onBack}
            size="md"
            className="text-sm"
            icon={<Icon icon="solar:arrow-left-bold" className="h-5 w-5" />}
            iconPosition="left"
          >
            {t("profiles.wizard.back")}
          </Button>
          <Button
            variant="default"
            onClick={() => onChoose(noriskSelected ? defaultPackId : null)}
            disabled={waitingForPacks}
            size="md"
            className="min-w-[180px] text-sm"
            icon={<Icon icon="solar:arrow-right-bold" className="h-5 w-5" />}
            iconPosition="right"
          >
            {t("profiles.wizard.next")}
          </Button>
        </div>
      }
    >
      <div className="flex min-h-[500px] flex-col justify-center gap-3 px-6 py-10">
        <NoriskChoice
          minecraftVersion={minecraftVersion}
          loader={loader}
          compatible={compatible}
          selected={noriskSelected}
          onSelectedChange={onWantsNoriskChange}
        />

        <p className="pt-3 text-center font-minecraft text-xs text-white/35">{t("profiles.wizard.nrcChangeLater")}</p>
      </div>
    </Modal>
  );
}
