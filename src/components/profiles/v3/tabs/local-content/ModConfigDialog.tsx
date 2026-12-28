import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "react-hot-toast";
import { Icon } from "@iconify/react";
import { Modal } from "../../../../ui/Modal";
import { Button } from "../../../../ui/buttons/Button";
import { SearchStyleTextArea } from "../../../../ui/Input";
import { PLAIN_TEXT } from "../../../../ui/typography";
import { EmptyStateV3 } from "../../shared/EmptyStateV3";
import { useConfirmDialog } from "../../../../../hooks/useConfirmDialog";
import { useThemeStore } from "../../../../../store/useThemeStore";
import { listModConfigFiles, readModConfigFile, writeModConfigFile } from "../../../../../services/profile-service";
import { breaksJson } from "../../../../../lib/mod-config";
import { parseErrorMessage } from "../../../../../utils/error-utils";

interface ModConfigDialogProps {
  profileId: string;
  modName: string;
  modPath: string;
  onClose: () => void;
}

interface OpenFile {
  name: string;
  saved: string;
  text: string;
}

export function ModConfigDialog({ profileId, modName, modPath, onClose }: ModConfigDialogProps) {
  const { t } = useTranslation();
  const accent = useThemeStore((s) => s.accentColor.value);
  const { confirm, confirmDialog } = useConfirmDialog();
  const [files, setFiles] = useState<string[] | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [file, setFile] = useState<OpenFile | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    let current = true;
    listModConfigFiles(profileId, modPath)
      .then((found) => {
        if (!current) return;
        setFiles(found);
        setSelected(found[0] ?? null);
      })
      .catch((err) => current && setError(parseErrorMessage(err)));
    return () => {
      current = false;
    };
  }, [profileId, modPath]);

  useEffect(() => {
    if (!selected) return;
    let current = true;
    setFile(null);
    setError(null);
    readModConfigFile(profileId, selected)
      .then((text) => current && setFile({ name: selected, saved: text, text }))
      .catch((err) => current && setError(parseErrorMessage(err)));
    return () => {
      current = false;
    };
  }, [profileId, selected]);

  const dirty = !!file && file.text !== file.saved;
  const broken = dirty && breaksJson(file.name, file.saved, file.text);

  const mayLeave = async () =>
    !dirty ||
    !!(await confirm({
      title: t("profiles.v3.modConfig.discardTitle"),
      message: t("profiles.v3.modConfig.discardMessage"),
      confirmText: t("profiles.v3.modConfig.discard"),
      type: "warning",
    }));

  const close = async () => {
    if (await mayLeave()) onClose();
  };

  const select = async (name: string) => {
    if (name !== selected && (await mayLeave())) setSelected(name);
  };

  const save = async () => {
    if (!file) return;
    setSaving(true);
    try {
      await writeModConfigFile(profileId, file.name, file.saved, file.text);
      setFile({ ...file, saved: file.text });
      toast.success(t("profiles.v3.modConfig.saved"));
    } catch (err) {
      toast.error(t("profiles.v3.modConfig.saveFailed", { error: parseErrorMessage(err) }));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      title={t("profiles.v3.modConfig.title", { name: modName })}
      titleIcon={<Icon icon="solar:tuning-2-bold" className="w-5 h-5" />}
      titleClassName={PLAIN_TEXT}
      onClose={close}
      closeOnClickOutside={!dirty}
      width="xl"
      footer={
        <div className="flex items-center justify-end gap-2">
          <span className="mr-auto font-minecraft text-xs text-white/50">
            {broken ? (
              <span className="text-rose-300">{t("profiles.v3.modConfig.brokenJson")}</span>
            ) : (
              t("profiles.v3.modConfig.hint")
            )}
          </span>
          <Button variant="secondary" size="sm" className={PLAIN_TEXT} onClick={close}>
            {t("common.close")}
          </Button>
          <Button variant="flat" size="sm" className={PLAIN_TEXT} disabled={!dirty || broken || saving} onClick={save}>
            {t("common.save")}
          </Button>
        </div>
      }
    >
      {confirmDialog}
      {files?.length === 0 ? (
        <EmptyStateV3
          icon="solar:tuning-2-bold"
          title={t("profiles.v3.modConfig.emptyTitle")}
          hint={t("profiles.v3.modConfig.emptyHint")}
        />
      ) : (
        <div className="flex h-[55vh] gap-4 p-5 font-minecraft normal-case">
          {files && (
            <div className="w-56 flex-shrink-0 space-y-1 overflow-y-auto custom-scrollbar">
              {files.map((name) => (
                <button
                  key={name}
                  type="button"
                  title={name}
                  onClick={() => void select(name)}
                  style={name === selected ? { backgroundColor: `${accent}33` } : undefined}
                  className={`w-full break-all rounded-md px-3 py-2 text-left text-xs transition-colors ${
                    name === selected ? "text-white" : "text-white/60 hover:bg-white/5 hover:text-white"
                  }`}
                >
                  {name}
                </button>
              ))}
            </div>
          )}
          <div className="min-w-0 flex-1">
            {error ? (
              <p className="text-sm text-rose-300">{t("profiles.v3.modConfig.loadFailed", { error })}</p>
            ) : file ? (
              <SearchStyleTextArea
                key={file.name}
                value={file.text}
                placeholder=""
                aria-label={file.name}
                disabled={saving}
                minHeight="calc(55vh - 4.25rem)"
                className="custom-scrollbar !font-mono !text-xs"
                onChange={(e) => setFile({ ...file, text: e.target.value })}
              />
            ) : (
              <p className="text-sm text-white/50">{t("common.loading")}</p>
            )}
          </div>
        </div>
      )}
    </Modal>
  );
}
