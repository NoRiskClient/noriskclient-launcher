import { useEffect, useState } from "react";
import { Icon } from "@iconify/react";
import { toast } from "react-hot-toast";
import { useTranslation } from "react-i18next";
import { modName, type VersionChangePlan } from "../../lib/version-change-plan";
import { copyProfile } from "../../services/profile-service";
import { disableMods, loadVersionChangePlan, updateMods } from "../../services/version-change-service";
import { useProfileStore } from "../../store/profile-store";
import type { LocalContentItem, Profile } from "../../types/profile";
import { parseErrorMessage } from "../../utils/error-utils";
import { warnAboutModConflicts } from "../../utils/mod-conflict-warning";
import { CheckboxV2 } from "../ui/CheckboxV2";
import { Modal } from "../ui/Modal";
import { Button } from "../ui/buttons/Button";

interface VersionChangeModalProps {
  profile: Profile;
  gameVersion: string;
  saveGameVersion: (version: string) => Promise<void>;
  onModsChanged: () => void;
  onClose: () => void;
}

interface OptionProps {
  label: string;
  hint?: string;
  checked: boolean;
  disabled: boolean;
  onChange: (checked: boolean) => void;
}

const namesOf = (mods: LocalContentItem[]) =>
  mods.map(modName).sort((a, b) => a.localeCompare(b)).join(", ");

function Option({ label, hint, checked, disabled, onChange }: OptionProps) {
  return (
    <div
      onClick={() => !disabled && onChange(!checked)}
      className={`flex items-start gap-3 rounded-lg border border-white/10 bg-black/20 px-3 py-2.5 ${
        disabled ? "opacity-50" : "cursor-pointer hover:border-white/20"
      }`}
    >
      <CheckboxV2 size="sm" checked={checked} disabled={disabled} onChange={onChange} className="mt-0.5" />
      <div className="min-w-0 flex-1 font-minecraft">
        <p className="text-sm text-white/90">{label}</p>
        {hint && <p className="mt-1 max-h-20 overflow-y-auto text-xs text-white/50 custom-scrollbar">{hint}</p>}
      </div>
    </div>
  );
}

export function VersionChangeModal({ profile, gameVersion, saveGameVersion, onModsChanged, onClose }: VersionChangeModalProps) {
  const { t } = useTranslation();
  const [plan, setPlan] = useState<VersionChangePlan | null>(null);
  const [checkError, setCheckError] = useState<string | null>(null);
  const [shouldUpdate, setShouldUpdate] = useState(true);
  const [shouldDisable, setShouldDisable] = useState(true);
  const [shouldCopy, setShouldCopy] = useState(false);
  const [isApplying, setIsApplying] = useState(false);

  useEffect(() => {
    let alive = true;
    loadVersionChangePlan(profile, gameVersion)
      .then((loaded) => alive && setPlan(loaded))
      .catch((err) => alive && setCheckError(parseErrorMessage(err)));
    return () => {
      alive = false;
    };
  }, [profile, gameVersion]);

  const isChecking = !plan && !checkError;

  const apply = async () => {
    setIsApplying(true);
    try {
      if (shouldCopy) {
        await copyProfile({
          source_profile_id: profile.id,
          new_profile_name: `${profile.name} (${profile.game_version})`,
          copy_all_files: true,
        });
        await useProfileStore.getState().fetchProfiles();
      }
      await saveGameVersion(gameVersion);
      if (plan) {
        const failed =
          (shouldUpdate ? await updateMods(profile.id, plan.updates) : 0) +
          (shouldDisable ? await disableMods(profile.id, plan.unsupported) : 0);
        if (failed > 0) toast.error(t("profiles.versionChange.partial", { count: failed }));
        if (shouldUpdate && plan.updates.length > 0) void warnAboutModConflicts(profile.id);
      }
    } catch (err) {
      toast.error(t("profiles.versionChange.failed", { error: parseErrorMessage(err) }));
    } finally {
      onModsChanged();
      onClose();
    }
  };

  return (
    <Modal
      title={t("profiles.versionChange.title", { from: profile.game_version, to: gameVersion })}
      onClose={() => !isApplying && onClose()}
      width="md"
      footer={
        <div className="flex justify-between">
          <Button variant="secondary" size="md" className="text-base" onClick={onClose} disabled={isApplying}>
            {t("common.cancel")}
          </Button>
          <Button variant="default" size="md" className="text-base" onClick={apply} disabled={isChecking || isApplying}>
            {isApplying ? <Icon icon="svg-spinners:ring-resize" className="h-6 w-6" /> : t("profiles.versionChange.apply")}
          </Button>
        </div>
      }
    >
      <div className="space-y-3 p-6">
        {isChecking && (
          <p className="flex items-center gap-2 font-minecraft text-sm text-white/60">
            <Icon icon="svg-spinners:ring-resize" className="h-4 w-4" />
            {t("profiles.versionChange.checking")}
          </p>
        )}
        {checkError && (
          <p className="font-minecraft text-sm text-red-400">{t("profiles.versionChange.checkFailed", { error: checkError })}</p>
        )}
        {plan && plan.updates.length > 0 && (
          <Option
            label={t("profiles.versionChange.update", { count: plan.updates.length })}
            hint={namesOf(plan.updates.map(({ mod }) => mod))}
            checked={shouldUpdate}
            disabled={isApplying}
            onChange={setShouldUpdate}
          />
        )}
        {plan && plan.unsupported.length > 0 && (
          <Option
            label={t("profiles.versionChange.disable", { count: plan.unsupported.length, version: gameVersion })}
            hint={namesOf(plan.unsupported)}
            checked={shouldDisable}
            disabled={isApplying}
            onChange={setShouldDisable}
          />
        )}
        {!isChecking && (
          <Option
            label={t("profiles.versionChange.copy", { version: profile.game_version })}
            hint={t("profiles.versionChange.copyHint", { name: `${profile.name} (${profile.game_version})` })}
            checked={shouldCopy}
            disabled={isApplying}
            onChange={setShouldCopy}
          />
        )}
        {plan && plan.unknown.length > 0 && (
          <p className="font-minecraft text-xs text-white/50">
            {t("profiles.versionChange.unknown", { names: namesOf(plan.unknown) })}
          </p>
        )}
      </div>
    </Modal>
  );
}
