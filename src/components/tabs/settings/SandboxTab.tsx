import { useTranslation } from "react-i18next";
import { DEFAULT_SANDBOX_SETTINGS } from "../../../types/launcherConfig";
import { SettingsSection } from "../../ui/settings/SettingsSection";
import { SandboxSettingsForm } from "../../profiles/settings/SandboxSettingsForm";
import { sandboxOptions } from "../../profiles/settings/sandbox-options";
import { useSettingsConfig, useSettingsKeywords } from "./settings-context";

export function SandboxTab() {
  const { t } = useTranslation();
  const kw = useSettingsKeywords();
  const { tempConfig, setTempConfig, saving } = useSettingsConfig();
  const sandbox = tempConfig?.sandbox ?? DEFAULT_SANDBOX_SETTINGS;
  const update = (patch: Partial<typeof sandbox>) =>
    tempConfig && setTempConfig({ ...tempConfig, sandbox: { ...sandbox, ...patch } });

  return (
    <SettingsSection
      id="settings-section-sandbox"
      title={t("sandbox.title")}
      description={t("sandbox.global.description")}
      icon="solar:shield-check-bold"
      keywords={kw("sandbox.title", "sandbox", "security", "sicherheit", "malware", "mods")}
    >
      <SandboxSettingsForm
        settings={sandbox}
        mode={sandbox.mode}
        modeOptions={sandboxOptions(t)}
        onModeChange={(mode) => update({ mode })}
        resolveMode={(mode) => mode}
        onChange={update}
        disabled={saving}
      />
    </SettingsSection>
  );
}
