import { useRef, useState } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { QUALITY_LABEL, SHARE_QUALITIES, type ShareQuality } from "../../lib/share";
import { cn } from "../../lib/utils";
import { menuItemClasses } from "../ui/design-system";
import { Popover } from "../friends/window/Popover";
import "./share.css";

export function QualityMenu({ quality, onPick }: { quality: ShareQuality; onPick: (quality: ShareQuality) => void }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLButtonElement>(null);
  return (
    <>
      <button
        ref={ref}
        type="button"
        className="vs-text-btn fw-meta fw-num"
        aria-haspopup="menu"
        aria-expanded={open}
        aria-label={`${t("voice.share.quality")}: ${QUALITY_LABEL[quality]}`}
        onClick={() => setOpen((v) => !v)}
      >
        {QUALITY_LABEL[quality]}
        <Icon icon="solar:alt-arrow-down-linear" className="h-3 w-3" />
      </button>
      <Popover open={open} onClose={() => setOpen(false)} anchorRef={ref} width={150} align="end">
        <div role="menu">
          {SHARE_QUALITIES.map((value) => (
            <button
              key={value}
              type="button"
              role="menuitemradio"
              aria-checked={value === quality}
              className={cn(menuItemClasses(true), "rounded hover:bg-white/5", value === quality ? "text-white" : "text-white/80 hover:text-white")}
              onClick={() => {
                onPick(value);
                setOpen(false);
              }}
            >
              <span className="flex-1">{QUALITY_LABEL[value]}</span>
              {value === quality && <Icon icon="solar:check-circle-linear" className="fw-accent h-3.5 w-3.5" />}
            </button>
          ))}
        </div>
      </Popover>
    </>
  );
}
