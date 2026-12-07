import type { TFunction } from "i18next";
import { SANDBOX_MODES, type SandboxMode, type SandboxOverrides, type SandboxSettings } from "../../../types/launcherConfig";
import type { ThemedSelectOption } from "../v3/shared/ThemedSelect";

const SANDBOX_ICONS: Record<SandboxMode | "default", string> = {
  default: "solar:global-bold",
  never: "solar:shield-cross-bold",
  unknown_mods: "solar:shield-warning-bold",
  always: "solar:shield-check-bold",
};

export function sandboxOptions(t: TFunction): ThemedSelectOption<SandboxMode>[] {
  return SANDBOX_MODES.map((mode) => ({ value: mode, label: t(`sandbox.mode.${mode}`), icon: SANDBOX_ICONS[mode] }));
}

export function applySandboxOverrides(global: SandboxSettings, overrides: SandboxOverrides): SandboxSettings {
  return {
    mode: overrides.mode ?? global.mode,
    allow_network: overrides.allow_network ?? global.allow_network,
    allow_downloads: overrides.allow_downloads ?? global.allow_downloads,
    allow_documents: overrides.allow_documents ?? global.allow_documents,
    extra_paths: overrides.extra_paths ?? global.extra_paths,
  };
}

export function profileSandboxOptions(t: TFunction): ThemedSelectOption<SandboxMode | "default">[] {
  return [{ value: "default", label: t("sandbox.mode.default"), icon: SANDBOX_ICONS.default }, ...sandboxOptions(t)];
}
