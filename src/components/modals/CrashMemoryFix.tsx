import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Icon } from "@iconify/react";
import { toast } from "react-hot-toast";
import { formatGb, leavesLittleMemory, maxHeapOf, memoryAfterCrash, withMaxHeap } from "../../lib/memory";
import { getGlobalJvmArgs, getGlobalMemorySettings, setGlobalJvmArgs, setGlobalMemorySettings } from "../../services/launcher-config-service";
import * as ProfileService from "../../services/profile-service";
import { useProfileStore } from "../../store/profile-store";
import type { FullMemory } from "../../types/crash-analysis";
import type { MemorySettings } from "../../types/launcherConfig";
import type { ProfileSettings } from "../../types/profile";
import { logError } from "../../utils/logging-utils";
import { Button } from "../ui/buttons/Button";
import { RangeSlider } from "../ui/RangeSlider";

const STEP_MB = 512;
const LEAST_MB = 2048;

interface MemorySetup {
  memory: MemorySettings;
  ownArgs: string | null;
}

interface Memory {
  before: MemorySetup;
  currentMb: number;
  suggestedMb: number;
  systemMb: number;
  forAllStandard: boolean;
}

async function loadGlobalSetup(): Promise<MemorySetup> {
  const [memory, args] = await Promise.all([getGlobalMemorySettings(), getGlobalJvmArgs()]);
  return { memory, ownArgs: args.use_global_jvm_args ? args.global_jvm_args : null };
}

const profileSetup = ({ memory, use_custom_jvm_args, jvm_args }: ProfileSettings): MemorySetup => ({
  memory,
  ownArgs: use_custom_jvm_args ? jvm_args : null,
});

const withMax = ({ memory, ownArgs }: MemorySetup, max: number): MemorySetup => ({
  memory: { ...memory, max },
  ownArgs: ownArgs && withMaxHeap(ownArgs, max),
});

async function loadMemory(profileId: string, full: FullMemory): Promise<Memory | null> {
  const [profile, systemMb, defaultMb] = await Promise.all([
    ProfileService.getProfile(profileId),
    ProfileService.getSystemRamMb(),
    ProfileService.getDefaultMemoryMaxMb(),
  ]);
  const before = profile.is_standard_version ? await loadGlobalSetup() : profileSetup(profile.settings);
  const currentMb = maxHeapOf(before.ownArgs ?? "") ?? before.memory.max;
  const suggestedMb = memoryAfterCrash(full, currentMb, defaultMb, systemMb);
  return suggestedMb === null ? null : { before, currentMb, suggestedMb, systemMb, forAllStandard: profile.is_standard_version };
}

export function CrashMemoryFix({ profileId, full }: { profileId: string; full: FullMemory }) {
  const { t } = useTranslation();
  const patchProfile = useProfileStore((s) => s.patchProfile);
  const [memory, setMemory] = useState<Memory | null>(null);
  const [selectedMb, setSelectedMb] = useState(0);
  const [applied, setApplied] = useState(false);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let open = true;
    loadMemory(profileId, full)
      .then((loaded) => {
        if (!open || !loaded) return;
        setMemory(loaded);
        setSelectedMb(loaded.suggestedMb);
      })
      .catch((e) => logError(`Could not read the memory settings after a crash: ${e}`));
    return () => {
      open = false;
    };
  }, [profileId, full]);

  if (!memory) return null;

  const [min, max] = full === "game" ? [memory.currentMb, memory.systemMb] : [Math.min(LEAST_MB, memory.suggestedMb), memory.currentMb];

  const save = async ({ memory: settings, ownArgs }: MemorySetup) => {
    if (!memory.forAllStandard) {
      await patchProfile(profileId, { settings: { memory: settings, ...(ownArgs !== null && { jvm_args: ownArgs }) } });
      return;
    }
    await setGlobalMemorySettings(settings);
    if (ownArgs !== null) await setGlobalJvmArgs({ global_jvm_args: ownArgs });
  };

  const toggle = async () => {
    setBusy(true);
    try {
      await save(applied ? memory.before : withMax(memory.before, selectedMb));
      setApplied(!applied);
    } catch (e) {
      logError(`Could not change the memory after a crash: ${e}`);
      toast.error(t("crash_analysis.toast.apply_error"));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="space-y-2 rounded-lg border border-white/10 bg-black/20 p-3 font-minecraft">
      <div className="flex items-start justify-between gap-3">
        <div>
          <p className="text-base text-white/90">{t(`crash_analysis.memory.${full}_title`)}</p>
          <p className="text-sm text-white/50">{t(`crash_analysis.memory.${full}_text`, { current: formatGb(memory.currentMb) })}</p>
        </div>
        <span className="shrink-0 text-2xl text-white">{formatGb(selectedMb)}</span>
      </div>
      <RangeSlider
        value={selectedMb}
        onChange={setSelectedMb}
        min={min}
        max={max}
        step={STEP_MB}
        showValue={false}
        disabled={applied || busy}
      />
      <div className="flex justify-between text-xs text-white/40">
        <span>{formatGb(min)}</span>
        <span>
          {t("profiles.settings.recommended")}: {formatGb(memory.suggestedMb)}
        </span>
        <span>{formatGb(max)}</span>
      </div>
      {leavesLittleMemory(selectedMb, memory.systemMb) && (
        <p className="flex items-center gap-2 text-xs text-amber-300/90">
          <Icon icon="solar:danger-triangle-bold" className="h-4 w-4 shrink-0" />
          {t("profiles.settings.memoryTooHigh")}
        </p>
      )}
      <div className="flex items-center justify-between gap-3">
        <p className="font-sans text-xs text-white/40">
          {memory.forAllStandard ? t("profiles.settings.appliesToAllStandard") : t("crash_analysis.applies_note")}
        </p>
        <Button
          variant={applied ? "secondary" : "success"}
          size="xs"
          disabled={busy || (!applied && selectedMb === memory.currentMb)}
          icon={<Icon icon={busy ? "svg-spinners:ring-resize" : applied ? "solar:check-circle-bold" : "solar:arrow-right-bold"} className="h-4 w-4" />}
          iconPosition="right"
          onClick={toggle}
          title={applied ? t("crash_analysis.undo_hint") : undefined}
        >
          {applied ? t("crash_analysis.applied") : t("crash_analysis.apply")}
        </Button>
      </div>
    </div>
  );
}
