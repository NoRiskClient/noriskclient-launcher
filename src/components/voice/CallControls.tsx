import { useRef, useState, type RefObject } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { useVoiceStore } from "../../store/voice-store";
import type { CallView } from "../../lib/voice-call";
import { DeviceMenu } from "./DeviceMenu";
import { InviteMenu } from "./InviteMenu";
import "./voice-call.css";

export function SegmentButton({
  label,
  icon,
  onClick,
  off,
  on,
  narrow,
  buttonRef,
  expanded,
}: {
  label: string;
  icon: string;
  onClick: () => void;
  off?: boolean;
  on?: boolean;
  narrow?: boolean;
  buttonRef?: RefObject<HTMLButtonElement>;
  expanded?: boolean;
}) {
  return (
    <button
      ref={buttonRef}
      type="button"
      className="vc-segment-btn no-radius"
      data-off={off}
      data-on={on}
      data-narrow={narrow}
      onClick={onClick}
      aria-label={label}
      aria-pressed={narrow ? undefined : off}
      aria-expanded={expanded}
    >
      <Icon icon={icon} className={narrow ? "h-3 w-3" : "h-4 w-4"} />
    </button>
  );
}

export function MuteButtons({ withDevices }: { withDevices: boolean }) {
  const { t } = useTranslation();
  const muted = useVoiceStore((s) => s.view.muted);
  const deafened = useVoiceStore((s) => s.view.deafened);
  const { toggleMute, toggleDeafen } = useVoiceStore.getState();
  const [menu, setMenu] = useState<"input" | "output" | null>(null);
  const inputRef = useRef<HTMLButtonElement>(null);
  const outputRef = useRef<HTMLButtonElement>(null);
  const toggle = (next: "input" | "output") =>
    setMenu((current) => (current === next ? null : next));

  return (
    <>
      <div className="vc-segment">
        <SegmentButton
          label={muted ? t("voice.unmute") : t("voice.mute")}
          icon={muted ? "mdi:microphone-off" : "solar:microphone-bold"}
          off={muted}
          onClick={() => void toggleMute()}
        />
        {withDevices && (
          <SegmentButton
            label={t("voice.devices.input")}
            icon="solar:alt-arrow-down-linear"
            narrow
            buttonRef={inputRef}
            expanded={menu === "input"}
            onClick={() => toggle("input")}
          />
        )}
      </div>
      <div className="vc-segment">
        <SegmentButton
          label={deafened ? t("voice.undeafen") : t("voice.deafen")}
          icon={deafened ? "mdi:headphones-off" : "solar:headphones-round-bold"}
          off={deafened}
          onClick={() => void toggleDeafen()}
        />
        {withDevices && (
          <SegmentButton
            label={t("voice.devices.output")}
            icon="solar:alt-arrow-down-linear"
            narrow
            buttonRef={outputRef}
            expanded={menu === "output"}
            onClick={() => toggle("output")}
          />
        )}
      </div>
      {withDevices && (
        <>
          <DeviceMenu
            kind="input"
            open={menu === "input"}
            onClose={() => setMenu(null)}
            anchorRef={inputRef}
          />
          <DeviceMenu
            kind="output"
            open={menu === "output"}
            onClose={() => setMenu(null)}
            anchorRef={outputRef}
          />
        </>
      )}
    </>
  );
}

export function InviteButton({ call }: { call: CallView }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLButtonElement>(null);
  return (
    <div className="vc-segment">
      <SegmentButton
        label={t("voice.invite")}
        icon="solar:user-plus-bold"
        buttonRef={ref}
        expanded={open}
        onClick={() => setOpen((v) => !v)}
      />
      <InviteMenu
        call={call}
        open={open}
        onClose={() => setOpen(false)}
        anchorRef={ref}
      />
    </div>
  );
}

export function AnswerButtons({
  group,
  incoming,
  wide,
}: {
  group: string;
  incoming: boolean;
  wide: boolean;
}) {
  const { t } = useTranslation();
  const { join, decline } = useVoiceStore.getState();
  const size = wide ? "vc-wide" : "";
  return (
    <>
      <button
        type="button"
        className={`fw-btn vc-btn-success ${size}`}
        onClick={() => void join(group)}
      >
        <Icon icon="solar:phone-calling-bold" className="h-4 w-4" />
        {incoming ? t("voice.accept") : t("voice.join")}
      </button>
      {incoming && (
        <button
          type="button"
          className={`fw-btn fw-btn-danger ${size}`}
          onClick={() => void decline(group)}
        >
          <Icon icon="solar:end-call-bold" className="h-4 w-4" />
          {t("voice.decline")}
        </button>
      )}
    </>
  );
}

export function HangUpButton({ wide }: { wide: boolean }) {
  const { t } = useTranslation();
  const hangUp = useVoiceStore((s) => s.hangUp);
  if (wide)
    return (
      <button
        type="button"
        className="fw-btn fw-btn-danger vc-wide"
        onClick={() => void hangUp()}
      >
        <Icon icon="solar:end-call-bold" className="h-4 w-4" />
        {t("voice.hang_up")}
      </button>
    );
  return (
    <button
      type="button"
      className="fw-btn fw-btn-danger"
      onClick={() => void hangUp()}
      aria-label={t("voice.hang_up")}
    >
      <Icon icon="solar:end-call-bold" className="h-4 w-4" />
    </button>
  );
}

export function TakeOverButton() {
  const { t } = useTranslation();
  const moved = useVoiceStore((s) => s.view.phase === "moved");
  const takeOver = useVoiceStore((s) => s.takeOver);
  if (!moved) return null;
  return (
    <button
      type="button"
      className="fw-btn fw-btn-ghost vc-wide"
      onClick={() => void takeOver()}
    >
      {t("voice.take_over")}
    </button>
  );
}
