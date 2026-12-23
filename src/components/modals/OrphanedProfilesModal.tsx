import { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { invoke } from "@tauri-apps/api/core";
import { Icon } from "@iconify/react";
import { toast } from "react-hot-toast";
import { useTranslation } from "react-i18next";
import { loaderLabel } from "../../lib/loader-icons";
import {
  planRestore,
  type OrphanedProfile,
  type OrphanedProfileChoice,
  type OrphanedProfileRestore,
} from "../../lib/orphaned-profiles";
import { restoreOrphanedProfile } from "../../services/profile-service";
import { useOrphanedProfilesStore } from "../../store/orphaned-profiles-store";
import { useProfileStore } from "../../store/profile-store";
import type { VersionManifest } from "../../types/minecraft";
import type { ModLoader } from "../../types/profile";
import { parseErrorMessage } from "../../utils/error-utils";
import { formatRelativeTime } from "../../utils/format-relative-time";
import { logError } from "../../utils/logging-utils";
import { CheckboxV2 } from "../ui/CheckboxV2";
import { Combobox } from "../ui/Combobox";
import { Modal } from "../ui/Modal";
import { Button } from "../ui/buttons/Button";

const LOADERS: ModLoader[] = ["vanilla", "fabric", "forge", "neoforge", "quilt"];

interface OrphanedProfilesModalProps {
  onClose: () => void;
}

export function OrphanedProfilesModal({ onClose }: OrphanedProfilesModalProps) {
  const { t } = useTranslation();
  const { orphans, remove } = useOrphanedProfilesStore();
  const [versions, setVersions] = useState<string[]>([]);
  const [choices, setChoices] = useState<Record<string, OrphanedProfileChoice>>({});
  const [isAdding, setIsAdding] = useState(false);

  useEffect(() => {
    invoke<VersionManifest>("get_minecraft_versions")
      .then((manifest) => setVersions(manifest.versions.map((version) => version.id)))
      .catch((err) => logError(`Failed to load Minecraft versions: ${err}`));
  }, []);

  const rows = orphans.map((orphan) => {
    const choice = choices[orphan.folder];
    const plan = planRestore(orphan, choice, versions);
    return { orphan, plan, checked: plan.restore !== null && (choice?.selected ?? true) };
  });
  const chosen = rows.flatMap(({ orphan, plan, checked }) => (checked && plan.restore ? [{ orphan, restore: plan.restore }] : []));

  const choose = (folder: string, change: Partial<OrphanedProfileChoice>) =>
    setChoices((current) => ({ ...current, [folder]: { selected: true, ...current[folder], ...change } }));

  const add = async () => {
    setIsAdding(true);
    const added = await restoreAll(chosen);
    await useProfileStore.getState().fetchProfiles();
    if (added.length > 0) toast.success(t("profiles.orphaned.added", { count: added.length }));
    onClose();
    added.forEach(remove);
  };

  const restoreAll = async (entries: { orphan: OrphanedProfile; restore: OrphanedProfileRestore }[]) => {
    const added: string[] = [];
    for (const { orphan, restore } of entries) {
      try {
        await restoreOrphanedProfile(restore);
        added.push(orphan.folder);
      } catch (err) {
        toast.error(t("profiles.orphaned.failed", { name: orphan.name, error: parseErrorMessage(err) }));
      }
    }
    return added;
  };

  return createPortal(
    <Modal
      title={t("profiles.orphaned.title")}
      onClose={() => !isAdding && onClose()}
      width="lg"
      footer={
        <div className="flex justify-between">
          <Button variant="secondary" size="md" className="text-base" onClick={onClose} disabled={isAdding}>
            {t("common.cancel")}
          </Button>
          <Button variant="default" size="md" className="text-base" onClick={add} disabled={isAdding || chosen.length === 0}>
            {isAdding ? (
              <Icon icon="svg-spinners:ring-resize" className="h-6 w-6" />
            ) : (
              t("profiles.orphaned.add", { count: chosen.length })
            )}
          </Button>
        </div>
      }
    >
      <div className="space-y-3 p-6 font-minecraft">
        <p className="text-sm text-white/60">{t("profiles.orphaned.description")}</p>
        {rows.map(({ orphan, plan, checked }) => (
          <div key={orphan.folder} className="flex items-center gap-3 rounded-lg border border-white/10 bg-black/20 px-3 py-2.5">
            <CheckboxV2
              size="sm"
              checked={checked}
              disabled={isAdding || !plan.restore}
              onChange={(selected) => choose(orphan.folder, { selected })}
            />
            <div className="min-w-0 flex-1">
              <p className="truncate text-sm text-white/90" title={orphan.folder}>
                {orphan.name}
              </p>
              <p className="truncate text-xs text-white/50">
                {plan.restore
                  ? orphan.lastPlayed && t("profiles.launcherImport.card.last_played", { time: formatRelativeTime(orphan.lastPlayed) })
                  : t("profiles.orphaned.choose")}
              </p>
            </div>
            <Combobox
              className="w-44 flex-shrink-0"
              selectOnly
              maxVisible={versions.length}
              value={plan.gameVersion ?? ""}
              options={versions}
              placeholder={t("profiles.orphaned.version")}
              disabled={isAdding}
              onChange={(gameVersion) => choose(orphan.folder, { gameVersion })}
            />
            <Combobox
              className="w-44 flex-shrink-0"
              selectOnly
              value={plan.loader ? loaderLabel(plan.loader) : ""}
              options={LOADERS.map(loaderLabel)}
              placeholder={t("profiles.orphaned.loader")}
              disabled={isAdding}
              onChange={(label) => choose(orphan.folder, { loader: LOADERS.find((loader) => loaderLabel(loader) === label) })}
            />
          </div>
        ))}
      </div>
    </Modal>,
    document.body,
  );
}
