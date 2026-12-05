import { useEffect, useState } from "react";
import { Icon } from "@iconify/react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useTranslation } from "react-i18next";
import { saveVoiceSetting, useVoiceStore } from "../../store/voice-store";
import { playVoiceCue } from "./VoiceSounds";
import { commandErrorKey, isLinked, METER_FLOOR_DB, meterPercent, type AudioDevice } from "../../lib/voice-call";
import { RangeSlider } from "../ui/RangeSlider";
import { FilterDropdown } from "../ui/FilterDropdown";
import { ToggleSwitch } from "../ui/ToggleSwitch";
import { SettingRow } from "../ui/settings/SettingRow";
import { SettingsSection } from "../ui/settings/SettingsSection";
import { toast } from "../ui/GlobalToaster";
import type { VoiceConfig } from "../../types/launcherConfig";
import "./voice-call.css";

type Tuning = Omit<VoiceConfig, "input_device" | "output_device">;

const SYSTEM = "";

function DeviceSelect({
  devices,
  value,
  icon,
  onChange,
}: {
  devices: AudioDevice[];
  value: string | null;
  icon: string;
  onChange: (id: string | null) => void;
}) {
  const { t } = useTranslation();
  const options = [{ value: SYSTEM, label: t("voice.settings.system_default") }, ...devices.map((d) => ({ value: d.id, label: d.name }))];
  return (
    <FilterDropdown
      value={value ?? SYSTEM}
      onChange={(id) => onChange(id === SYSTEM ? null : id)}
      options={options}
      icon={icon}
      className="w-full"
    />
  );
}

function useMicTest() {
  const { t } = useTranslation();
  const [active, setActive] = useState(false);
  const [level, setLevel] = useState(METER_FLOOR_DB);

  useEffect(() => {
    const stopped = listen<boolean>("voice:mic_test", (e) => {
      setActive(e.payload);
      if (!e.payload) setLevel(METER_FLOOR_DB);
    });
    const levels = listen<number>("voice:level", (e) => setLevel(e.payload));
    return () => {
      void stopped.then((off) => off());
      void levels.then((off) => off());
      void invoke("voice_stop_mic_test").catch(() => {});
    };
  }, []);

  const toggle = () => {
    const starting = !active;
    setActive(starting);
    void invoke(starting ? "voice_start_mic_test" : "voice_stop_mic_test").catch((e) => {
      setActive(!starting);
      toast.error(t(commandErrorKey(e)));
    });
  };

  return { active, level, toggle };
}

export function VoiceSettings() {
  const { t } = useTranslation();
  const inCall = useVoiceStore((s) => isLinked(s.view));
  const devices = useVoiceStore((s) => s.devices);
  const loadDevices = useVoiceStore((s) => s.loadDevices);
  const pickDevice = useVoiceStore((s) => s.pickDevice);
  const setSoundVolume = useVoiceStore((s) => s.setSoundVolume);
  const [tuning, setTuning] = useState<Tuning | null>(null);
  const test = useMicTest();

  useEffect(() => {
    loadDevices();
    void invoke<Tuning>("voice_tuning").then(setTuning).catch(() => setTuning(null));
  }, [loadDevices]);

  const tune = (patch: Partial<Tuning>, save: boolean) => {
    if (!tuning) return;
    const next = { ...tuning, ...patch };
    setTuning(next);
    setSoundVolume(next.sound_volume);
    if (save) void saveVoiceSetting("voice_set_tuning", { tuning: next });
  };

  return (
    <SettingsSection title={t("voice.settings.title")} icon="solar:microphone-bold">
      {devices && (
        <>
          <SettingRow label={t("voice.devices.input")} vertical>
            <DeviceSelect devices={devices.inputs} value={devices.input} icon="solar:microphone-bold" onChange={(id) => pickDevice("input", id)} />
          </SettingRow>
          <SettingRow label={t("voice.devices.output")} vertical>
            <DeviceSelect devices={devices.outputs} value={devices.output} icon="solar:headphones-round-bold" onChange={(id) => pickDevice("output", id)} />
          </SettingRow>
        </>
      )}
      {tuning && (
        <>
          <SettingRow label={t("voice.settings.input_volume")} vertical>
            <RangeSlider
              value={tuning.input_volume}
              min={0}
              max={200}
              step={5}
              unit="%"
              showValue
              onChange={(v) => tune({ input_volume: v }, false)}
              onChangeEnd={(v) => tune({ input_volume: v }, true)}
            />
          </SettingRow>
          <SettingRow label={t("voice.settings.output_volume")} vertical>
            <RangeSlider
              value={tuning.output_volume}
              min={0}
              max={200}
              step={5}
              unit="%"
              showValue
              onChange={(v) => tune({ output_volume: v }, false)}
              onChangeEnd={(v) => tune({ output_volume: v }, true)}
            />
          </SettingRow>
          <SettingRow label={t("voice.settings.sound_volume")} vertical>
            <RangeSlider
              value={tuning.sound_volume}
              min={0}
              max={100}
              step={5}
              unit="%"
              showValue
              onChange={(v) => tune({ sound_volume: v }, false)}
              onChangeEnd={(v) => {
                tune({ sound_volume: v }, true);
                playVoiceCue("call_join");
              }}
            />
          </SettingRow>
          <SettingRow label={t("voice.settings.mic_test")} description={inCall ? t("voice.settings.mic_test_busy") : t("voice.settings.mic_test_long")} vertical>
            <div className="flex items-center gap-3">
              <button type="button" className="fw-btn fw-btn-ghost shrink-0" onClick={test.toggle} disabled={inCall && !test.active}>
                <Icon icon={test.active ? "solar:stop-bold" : "solar:microphone-bold"} className="h-4 w-4" />
                {test.active ? t("voice.settings.mic_test_stop") : t("voice.settings.mic_test_start")}
              </button>
              <div className="vc-meter" role="meter" aria-valuemin={0} aria-valuemax={100} aria-valuenow={meterPercent(test.level)}>
                <div className="vc-meter-fill" data-open={test.level >= tuning.threshold_db} style={{ width: `${meterPercent(test.level)}%` }} />
                <div className="vc-meter-threshold" style={{ left: `${meterPercent(tuning.threshold_db)}%` }} />
              </div>
            </div>
          </SettingRow>
          <SettingRow label={t("voice.settings.sensitivity")} description={t("voice.settings.sensitivity_long")} vertical>
            <RangeSlider
              value={tuning.threshold_db}
              min={METER_FLOOR_DB}
              max={0}
              step={1}
              unit=" dB"
              showValue
              onChange={(v) => tune({ threshold_db: v }, false)}
              onChangeEnd={(v) => tune({ threshold_db: v }, true)}
            />
          </SettingRow>
          <SettingRow label={t("voice.settings.noise_suppression")} description={t("voice.settings.noise_suppression_long")}>
            <ToggleSwitch checked={tuning.noise_suppression} onChange={() => tune({ noise_suppression: !tuning.noise_suppression }, true)} size="md" />
          </SettingRow>
        </>
      )}
    </SettingsSection>
  );
}
