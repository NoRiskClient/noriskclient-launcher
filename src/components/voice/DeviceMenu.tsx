import { useEffect, type RefObject } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { menuItemClasses } from "../ui/design-system";
import { cn } from "../../lib/utils";
import { Popover } from "../friends/window/Popover";
import { useVoiceStore } from "../../store/voice-store";
import type { AudioDevice } from "../../lib/voice-call";

export function DeviceMenu({
  kind,
  open,
  onClose,
  anchorRef,
}: {
  kind: "input" | "output";
  open: boolean;
  onClose: () => void;
  anchorRef: RefObject<HTMLElement>;
}) {
  const { t } = useTranslation();
  const devices = useVoiceStore((s) => s.devices);
  const loadDevices = useVoiceStore((s) => s.loadDevices);
  const pickDevice = useVoiceStore((s) => s.pickDevice);

  useEffect(() => {
    if (open) loadDevices();
  }, [open, loadDevices]);

  const list = devices ? (kind === "input" ? devices.inputs : devices.outputs) : [];
  const current = devices ? devices[kind] : null;

  const pick = (device: AudioDevice) => {
    pickDevice(kind, device.isDefault ? null : device.id);
    onClose();
  };

  return (
    <Popover open={open} onClose={onClose} anchorRef={anchorRef} width={260} side="bottom" align="start">
      <div className="fw-label px-2.5 pb-1 pt-1.5">{t(kind === "input" ? "voice.devices.input" : "voice.devices.output")}</div>
      {devices ? (
        <div role="menu">
          {list.map((device) => {
            const selected = current ? current === device.id : device.isDefault;
            return (
              <button
                key={device.id}
                type="button"
                role="menuitemradio"
                aria-checked={selected}
                className={cn(menuItemClasses(true), "rounded hover:bg-white/5", selected ? "text-white" : "text-white/80 hover:text-white")}
                onClick={() => pick(device)}
              >
                <span className="min-w-0 flex-1 truncate">{device.name}</span>
                {selected && <Icon icon="solar:check-circle-linear" className="fw-accent h-3.5 w-3.5 shrink-0" />}
              </button>
            );
          })}
        </div>
      ) : (
        <div className="fw-meta fw-faint px-2.5 py-2">{t("common.loading")}</div>
      )}
    </Popover>
  );
}
