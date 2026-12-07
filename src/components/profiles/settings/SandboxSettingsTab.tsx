import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type { Profile, ProfilePatch } from "../../../types/profile";
import { DEFAULT_SANDBOX_SETTINGS, type SandboxOverrides, type SandboxSettings } from "../../../types/launcherConfig";
import { getLauncherConfig } from "../../../services/launcher-config-service";
import { logError } from "../../../utils/logging-utils";
import { applySandboxOverrides, profileSandboxOptions } from "./sandbox-options";
import { SandboxSettingsForm } from "./SandboxSettingsForm";
import { Section } from "./SettingsSection";

interface SandboxSettingsTabProps {
  editedProfile: Profile;
  updateProfile: (patch: ProfilePatch, delayMs?: number) => void;
}

export function SandboxSettingsTab({ editedProfile, updateProfile }: SandboxSettingsTabProps) {
  const { t } = useTranslation();
  const [global, setGlobal] = useState<SandboxSettings>(DEFAULT_SANDBOX_SETTINGS);

  useEffect(() => {
    getLauncherConfig()
      .then((config) => setGlobal(config.sandbox))
      .catch((error) => logError(`[Sandbox] Could not load the global sandbox settings: ${error}`));
  }, []);

  const overrides = editedProfile.settings?.sandbox ?? {};
  const save = (next: SandboxOverrides) => updateProfile({ settings: { sandbox: next } });

  return (
    <div className="space-y-4">
      <Section title={t("sandbox.title")} description={t("sandbox.global.description")}>
        <SandboxSettingsForm
          settings={applySandboxOverrides(global, overrides)}
          mode={overrides.mode ?? "default"}
          modeOptions={profileSandboxOptions(t)}
          onModeChange={(mode) => save({ ...overrides, mode: mode === "default" ? null : mode })}
          resolveMode={(mode) => (mode === "default" ? global.mode : mode)}
          onChange={(patch) => save({ ...overrides, ...patch })}
        />
        <p className="mt-2 font-minecraft text-xs text-white/50">{t("sandbox.profile.description")}</p>
      </Section>
    </div>
  );
}
