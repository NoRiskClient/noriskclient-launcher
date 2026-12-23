import { useEffect, useState } from "react";
import { Icon } from "@iconify/react";
import { toast } from "react-hot-toast";
import { useTranslation } from "react-i18next";

import { useKeyCapture } from "../../../hooks/useKeyCapture";
import { cn } from "../../../lib/utils";
import { detectKeyboardLayout, useKeyboardLayoutStore } from "../../../store/keyboard-layout-store";
import { useThemeStore } from "../../../store/useThemeStore";
import { bindingLabel, UNBOUND } from "../../../utils/keybinds";
import { IconAction } from "./SettingsSection";

interface KeybindInputProps {
  value: string;
  label: string;
  onChange: (value: string) => void;
}

export function KeybindInput({ value, label, onChange }: KeybindInputProps) {
  const { t } = useTranslation();
  const accent = useThemeStore((state) => state.accentColor.value);
  const layout = useKeyboardLayoutStore((state) => state.labels);
  const [recording, setRecording] = useState(false);
  const bound = value !== UNBOUND;

  useEffect(() => {
    void detectKeyboardLayout();
  }, []);

  useKeyCapture(recording, {
    onCapture: (binding) => {
      setRecording(false);
      onChange(binding);
    },
    onUnknownKey: () => toast.error(t("profiles.settings.gameOptions.keybinds.unknownKey")),
    onCancel: () => setRecording(false),
  });

  const name = bound
    ? bindingLabel(value, layout, {
        left: t("profiles.settings.gameOptions.keybinds.mouseLeft"),
        right: t("profiles.settings.gameOptions.keybinds.mouseRight"),
        middle: t("profiles.settings.gameOptions.keybinds.mouseMiddle"),
        button: (number) => t("profiles.settings.gameOptions.keybinds.mouseButton", { number }),
      })
    : t("hotkey.none");

  return (
    <div className="flex w-full items-center gap-2">
      <button
        type="button"
        aria-label={`${label}: ${recording ? t("hotkey.press") : name}`}
        onClick={() => setRecording(true)}
        className={cn(
          "flex h-10 min-w-0 flex-1 items-center justify-center gap-2 rounded-lg border px-4 font-minecraft text-sm transition-colors",
          recording ? "text-white" : "border-white/10 bg-black/50 hover:border-white/20",
          !recording && (bound ? "text-white" : "text-white/40"),
        )}
        style={recording ? { borderColor: accent, backgroundColor: `${accent}20` } : undefined}
      >
        {recording && <Icon icon="svg-spinners:pulse-rings-3" className="h-4 w-4 shrink-0" style={{ color: accent }} />}
        <span className="truncate">{recording ? t("hotkey.press") : name}</span>
      </button>
      <IconAction
        icon="solar:close-circle-bold"
        label={t("profiles.settings.gameOptions.keybinds.unbind")}
        disabled={!bound || recording}
        onClick={() => onChange(UNBOUND)}
      />
    </div>
  );
}
