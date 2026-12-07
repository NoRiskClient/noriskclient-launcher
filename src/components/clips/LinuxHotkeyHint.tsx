import { useEffect, useState } from "react";
import { Icon } from "@iconify/react";
import { invoke } from "@tauri-apps/api/core";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { useTranslation } from "react-i18next";
import { toast } from "react-hot-toast";
import { isLinux } from "../../utils/platform";
import { logError } from "../../utils/logging-utils";

interface HotkeySetup {
  backend: "portal" | "x11" | "xwayland" | "unavailable" | null;
  desktop: string;
  needs_manual_binding: boolean;
  bind_lines: string[];
  unassigned: boolean;
  taken: string[];
}

interface LinuxHotkeyHintProps {
  hotkeys: string[];
}

export function LinuxHotkeyHint({ hotkeys }: LinuxHotkeyHintProps) {
  const { t } = useTranslation();
  const [setup, setSetup] = useState<HotkeySetup | null>(null);
  const signature = hotkeys.join("|");

  useEffect(() => {
    if (!isLinux()) return;
    let cancelled = false;
    const load = () =>
      invoke<HotkeySetup | null>("clip_hotkey_setup")
        .then((found) => {
          if (!cancelled) setSetup(found);
        })
        .catch((error) => logError(`[LinuxHotkeyHint] Could not read the hotkey setup: ${error}`));
    load();
    const again = window.setTimeout(load, 2000);
    return () => {
      cancelled = true;
      window.clearTimeout(again);
    };
  }, [signature]);

  if (setup && setup.taken.length > 0) {
    return (
      <div className="mt-3 rounded-lg border border-yellow-400/30 bg-yellow-400/10 px-3 py-2">
        <p className="flex items-start gap-2 font-minecraft text-xs leading-relaxed text-yellow-100">
          <Icon icon="solar:keyboard-bold" className="mt-0.5 h-4 w-4 shrink-0 text-yellow-300" />
          {t("settings.clips.hotkeys.linux.taken", { keys: setup.taken.join(", ") })}
        </p>
      </div>
    );
  }

  if (setup?.unassigned) {
    return (
      <div className="mt-3 rounded-lg border border-yellow-400/30 bg-yellow-400/10 px-3 py-2">
        <p className="flex items-start gap-2 font-minecraft text-xs leading-relaxed text-yellow-100">
          <Icon icon="solar:keyboard-bold" className="mt-0.5 h-4 w-4 shrink-0 text-yellow-300" />
          {t("settings.clips.hotkeys.linux.unassigned")}
        </p>
        <button
          type="button"
          onClick={() =>
            invoke<boolean>("clip_hotkey_configure")
              .then((opened) => {
                if (!opened) toast(t("settings.clips.hotkeys.linux.configure_manual"));
              })
              .catch(() => toast(t("settings.clips.hotkeys.linux.configure_manual")))
          }
          className="mt-2 rounded-md border border-white/15 bg-black/30 px-2 py-1 font-minecraft text-xs text-white/80 hover:border-white/30 hover:text-white"
        >
          {t("settings.clips.hotkeys.linux.configure")}
        </button>
      </div>
    );
  }

  if (!setup || !setup.needs_manual_binding || setup.bind_lines.length === 0) return null;

  const hyprland = setup.desktop === "Hyprland";
  const text = setup.bind_lines.join("\n");

  return (
    <div className="mt-3 rounded-lg border border-sky-400/30 bg-sky-400/10 px-3 py-2">
      <p className="flex items-start gap-2 font-minecraft text-xs leading-relaxed text-sky-100">
        <Icon icon="solar:keyboard-bold" className="mt-0.5 h-4 w-4 shrink-0 text-sky-300" />
        {t(
          hyprland
            ? "settings.clips.hotkeys.linux.hyprland"
            : setup.backend === "xwayland"
              ? "settings.clips.hotkeys.linux.xwayland"
              : "settings.clips.hotkeys.linux.manual",
        )}
      </p>
      <div className="mt-2 flex items-start gap-2">
        <pre className="min-w-0 flex-1 overflow-x-auto rounded-md bg-black/40 px-2 py-1.5 font-mono text-[11px] leading-relaxed text-white/90">
          {text}
        </pre>
        <button
          type="button"
          onClick={() =>
            writeText(text)
              .then(() => toast.success(t("settings.clips.hotkeys.linux.copied")))
              .catch((error) => logError(`[LinuxHotkeyHint] Could not copy the bind lines: ${error}`))
          }
          className="shrink-0 rounded-md border border-white/15 bg-black/30 p-1.5 text-white/70 hover:border-white/30 hover:text-white"
          title={t("settings.clips.hotkeys.linux.copy")}
        >
          <Icon icon="solar:copy-bold" className="h-4 w-4" />
        </button>
      </div>
    </div>
  );
}
