import { useState } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { cn } from "../../lib/utils";
import { MCREAL_REPORT_NOTE_MAX_LENGTH, MCREAL_REPORT_REASONS, type McRealReportReason } from "../../types/mcreal";

interface McRealReportFormProps {
  onSubmit: (reasons: McRealReportReason[], note: string) => Promise<void>;
}

export function McRealReportForm({ onSubmit }: McRealReportFormProps) {
  const { t } = useTranslation();
  const [reasons, setReasons] = useState<McRealReportReason[]>([]);
  const [note, setNote] = useState("");
  const [sending, setSending] = useState(false);

  const toggle = (reason: McRealReportReason) =>
    setReasons((chosen) => (chosen.includes(reason) ? chosen.filter((r) => r !== reason) : [...chosen, reason]));

  const submit = async () => {
    setSending(true);
    try {
      await onSubmit(reasons, note);
    } finally {
      setSending(false);
    }
  };

  return (
    <div className="fw-root !border-0 !bg-transparent !bg-none space-y-3">
      <p className="fw-meta fw-faint">{t("mcreal.report.why")}</p>
      <div className="space-y-1">
        {MCREAL_REPORT_REASONS.map((reason) => {
          const chosen = reasons.includes(reason);
          return (
            <button
              key={reason}
              type="button"
              onClick={() => toggle(reason)}
              className="themed-radius flex w-full items-center gap-3 bg-transparent px-2 py-2 text-left active:bg-white/5"
              aria-pressed={chosen}
            >
              <Icon icon={chosen ? "solar:check-square-bold" : "solar:stop-linear"} className={cn("h-5 w-5", chosen ? "fw-accent" : "fw-faint")} />
              <span className="fw-name fw-ink">{t(`mcreal.report.reason.${reason}`)}</span>
            </button>
          );
        })}
      </div>
      <textarea
        value={note}
        maxLength={MCREAL_REPORT_NOTE_MAX_LENGTH}
        onChange={(e) => setNote(e.target.value)}
        placeholder={t("mcreal.report.note")}
        rows={3}
        className="fw-field fw-name w-full resize-none px-3 py-2 text-base"
      />
      <button
        type="button"
        disabled={reasons.length === 0 || sending}
        onClick={() => void submit()}
        className="fw-btn w-full justify-center disabled:opacity-50"
      >
        {t("mcreal.report.submit")}
      </button>
    </div>
  );
}
