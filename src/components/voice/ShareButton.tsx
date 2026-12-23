import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useShareStore } from "../../store/share-store";
import { isMobile } from "../../lib/platform";
import { SHARE_DISABLED } from "../../lib/share";
import type { CallView } from "../../lib/voice-call";
import { SegmentButton } from "./CallControls";
import { SharePicker } from "./SharePicker";
import { useIsCallHere } from "./hooks";
import "./share.css";

export function ShareButton({ call }: { call: CallView }) {
  const { t } = useTranslation();
  const availability = useShareStore((s) => s.availability);
  const sharing = useShareStore((s) => s.own.phase !== "idle");
  const loadAvailability = useShareStore((s) => s.loadAvailability);
  const isCallHere = useIsCallHere(call);
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLButtonElement>(null);
  const close = useCallback(() => {
    setOpen(false);
    ref.current?.focus();
  }, []);

  useEffect(() => {
    if (!isMobile) loadAvailability();
  }, [loadAvailability, call.group]);

  if (isMobile || !isCallHere || !availability || availability.reason === SHARE_DISABLED) return null;
  return (
    <div className="vc-segment">
      <SegmentButton
        label={sharing ? t("voice.share.change") : t("voice.share.start")}
        icon="mdi:monitor-share"
        buttonRef={ref}
        expanded={open}
        on={sharing}
        onClick={() => setOpen(true)}
      />
      {open && <SharePicker call={call} availability={availability} onClose={close} />}
    </div>
  );
}
