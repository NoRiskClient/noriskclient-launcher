import { useEffect, useRef, useState } from "react";
import { Icon } from "@iconify/react";
import { open } from "@tauri-apps/plugin-dialog";
import { useTranslation } from "react-i18next";
import type { SandboxMode, SandboxSettings } from "../../../types/launcherConfig";
import { useConfirmDialog } from "../../../hooks/useConfirmDialog";
import { getSandboxUnavailableReason } from "../../../services/launcher-config-service";
import { logError } from "../../../utils/logging-utils";
import { AccentButton } from "../../ui/AccentButton";
import { PATH_FIELD_CLASS } from "../../ui/settings/path-field";
import { redactUserPath } from "../../../lib/streamer-mode";
import { useStreamerMode } from "../../../store/streamer-mode-store";
import { SettingRow } from "../../ui/settings/SettingRow";
import { ToggleSwitch } from "../../ui/ToggleSwitch";
import { ThemedSelect, type ThemedSelectOption } from "../v3/shared/ThemedSelect";

const PERMISSIONS = ["allow_network", "allow_downloads", "allow_documents"] as const;

interface SandboxSettingsFormProps<M extends string> {
  settings: SandboxSettings;
  mode: M;
  modeOptions: ThemedSelectOption<M>[];
  onModeChange: (mode: M) => void;
  resolveMode: (mode: M) => SandboxMode;
  onChange: (patch: Partial<Omit<SandboxSettings, "mode">>) => void;
  disabled?: boolean;
}

export function SandboxSettingsForm<M extends SandboxMode | "default">({
  settings,
  mode,
  modeOptions,
  onModeChange,
  resolveMode,
  onChange,
  disabled = false,
}: SandboxSettingsFormProps<M>) {
  const { t } = useTranslation();
  const [folder, setFolder] = useState("");
  const streamerMode = useStreamerMode();
  const [unavailableReason, setUnavailableReason] = useState<string | null>(null);
  const [copied, setCopied] = useState<string | null>(null);
  const copiedTimeout = useRef<ReturnType<typeof setTimeout>>();
  const { confirm, confirmDialog } = useConfirmDialog();

  useEffect(() => {
    getSandboxUnavailableReason()
      .then(setUnavailableReason)
      .catch((error) => logError(`[Sandbox] Could not check whether the sandbox works here: ${error}`));
    return () => clearTimeout(copiedTimeout.current);
  }, []);

  const changeMode = async (next: M) => {
    if (settings.mode !== "never" && resolveMode(next) === "never") {
      const sure = await confirm({
        title: t("sandbox.disable.title"),
        message: t("sandbox.disable.message"),
        confirmText: t("sandbox.disable.confirm"),
        type: "danger",
        icon: "solar:shield-cross-bold",
      });
      if (!sure) return;
    }
    onModeChange(next);
  };

  const copyFolder = async (path: string) => {
    try {
      await navigator.clipboard.writeText(path);
      setCopied(path);
      clearTimeout(copiedTimeout.current);
      copiedTimeout.current = setTimeout(() => setCopied(null), 1500);
    } catch (error) {
      logError(`[Sandbox] Could not copy the folder path: ${error}`);
    }
  };
  const trimmed = folder.trim();
  const canAdd = trimmed.length > 0 && !settings.extra_paths.includes(trimmed);

  const addFolder = () => {
    if (!canAdd) return;
    onChange({ extra_paths: [...settings.extra_paths, trimmed] });
    setFolder("");
  };

  const browse = async () => {
    try {
      const picked = await open({ directory: true, multiple: false, title: t("sandbox.folders.browse") });
      if (typeof picked === "string") setFolder(picked);
    } catch (error) {
      logError(`[Sandbox] Folder picker failed: ${error}`);
    }
  };

  return (
    <div className="space-y-3">
      {confirmDialog}
      <ThemedSelect value={mode} options={modeOptions} onChange={changeMode} />
      {settings.mode !== "never" && unavailableReason && (
        <div className="flex items-start gap-2 rounded-md border border-red-500/40 bg-red-500/10 p-3 font-minecraft text-sm text-red-200">
          <Icon icon="solar:danger-triangle-bold" className="w-4 h-4 mt-0.5 flex-shrink-0" />
          <span>{t("sandbox.unavailable", { reason: unavailableReason })}</span>
        </div>
      )}
      <div className={settings.mode === "never" ? "opacity-60 pointer-events-none" : ""} aria-disabled={settings.mode === "never"}>
          {PERMISSIONS.map((key) => (
            <SettingRow
              key={key}
              label={t(`sandbox.${key}`)}
              description={t(`sandbox.${key}.description`)}
              disabled={disabled}
            >
              <ToggleSwitch
                checked={settings[key]}
                onChange={(checked) => onChange({ [key]: checked })}
                disabled={disabled}
                size="md"
              />
            </SettingRow>
          ))}
          <SettingRow
            label={t("sandbox.folders")}
            description={t("sandbox.folders.description")}
            disabled={disabled}
            vertical
          >
            <div className="space-y-2">
              <div className="flex gap-3">
                <input
                  type="text"
                  value={folder}
                  onChange={(e) => setFolder(e.target.value)}
                  onKeyDown={(e) => e.key === "Enter" && addFolder()}
                  placeholder={t("sandbox.folders.placeholder")}
                  className={PATH_FIELD_CLASS}
                  disabled={disabled}
                />
                <AccentButton
                  className="w-12 h-12 px-0"
                  icon="solar:folder-open-bold"
                  title={t("sandbox.folders.browse")}
                  disabled={disabled}
                  onClick={browse}
                />
                <AccentButton
                  className="w-12 h-12 px-0"
                  icon="solar:add-circle-bold"
                  title={t("sandbox.folders.add")}
                  disabled={disabled || !canAdd}
                  onClick={addFolder}
                />
              </div>
              {settings.extra_paths.map((path) => (
                <div key={path} className="flex gap-3">
                  <button
                    type="button"
                    onClick={() => copyFolder(path)}
                    title={t("sandbox.folders.copy")}
                    className={`${PATH_FIELD_CLASS} flex min-w-0 items-center justify-between gap-2 text-left hover:bg-black/30`}
                  >
                    <span className="truncate">{redactUserPath(path, streamerMode)}</span>
                    <Icon
                      icon={copied === path ? "solar:check-circle-bold" : "solar:copy-linear"}
                      className="w-4 h-4 flex-shrink-0 opacity-60"
                    />
                  </button>
                  <AccentButton
                    className="w-12 h-12 px-0"
                    icon="solar:trash-bin-trash-bold"
                    title={t("sandbox.folders.remove")}
                    disabled={disabled}
                    onClick={() => onChange({ extra_paths: settings.extra_paths.filter((p) => p !== path) })}
                  />
                </div>
              ))}
            </div>
          </SettingRow>
      </div>
    </div>
  );
}
