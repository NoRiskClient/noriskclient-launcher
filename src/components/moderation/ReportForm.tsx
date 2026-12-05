import { useState } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { cn } from "../../lib/utils";
import { isMobile } from "../../lib/platform";
import { Checkbox } from "../ui/Checkbox";
import { SearchStyleTextArea } from "../ui/Input";
import { Button } from "../ui/buttons/Button";
import { REPORT_NOTE_MAX_LENGTH, REPORT_REASONS, type ReportReason } from "../../types/report";

interface ReportFormProps<R extends string> {
  onSubmit: (reasons: R[], note: string) => Promise<void>;
  options?: readonly R[];
  labelKey?: (reason: R) => string;
  single?: boolean;
  noteMaxLength?: number;
}

const contentReasonLabel = (reason: string) => `mcreal.report.reason.${reason}`;

export function ReportForm<R extends string = ReportReason>({
  onSubmit,
  options = REPORT_REASONS as unknown as readonly R[],
  labelKey = contentReasonLabel,
  single = false,
  noteMaxLength = REPORT_NOTE_MAX_LENGTH,
}: ReportFormProps<R>) {
  const { t } = useTranslation();
  const [reasons, setReasons] = useState<R[]>([]);
  const [note, setNote] = useState("");
  const [sending, setSending] = useState(false);

  const toggle = (reason: R) =>
    setReasons((chosen) =>
      chosen.includes(reason) ? chosen.filter((r) => r !== reason) : single ? [reason] : [...chosen, reason],
    );

  const submit = async () => {
    setSending(true);
    try {
      await onSubmit(reasons, note);
    } finally {
      setSending(false);
    }
  };

  if (!isMobile) {
    return (
      <div className="space-y-4">
        <p className="font-minecraft text-sm text-white/60">{t("mcreal.report.why")}</p>
        <div className="space-y-2">
          {options.map((reason) => (
            <Checkbox
              key={reason}
              checked={reasons.includes(reason)}
              onChange={() => toggle(reason)}
              label={t(labelKey(reason))}
              customSize="md"
              labelFont="font-minecraft text-base normal-case"
            />
          ))}
        </div>
        <SearchStyleTextArea
          value={note}
          maxLength={noteMaxLength}
          onChange={(e) => setNote(e.target.value)}
          placeholder={t("mcreal.report.note")}
          minHeight="72px"
        />
        <div className="flex justify-end">
          <Button variant="destructive" disabled={reasons.length === 0 || sending} onClick={() => void submit()}>
            {t("mcreal.report.submit")}
          </Button>
        </div>
      </div>
    );
  }

  return (
    <div className="fw-root !border-0 !bg-transparent !bg-none space-y-3">
      <p className="fw-meta fw-faint">{t("mcreal.report.why")}</p>
      <div className="space-y-1">
        {options.map((reason) => {
          const chosen = reasons.includes(reason);
          return (
            <button
              key={reason}
              type="button"
              onClick={() => toggle(reason)}
              className="themed-radius flex w-full items-center gap-3 bg-transparent px-2 py-2 text-left active:bg-white/5"
              aria-pressed={chosen}
            >
              <Icon icon={single ? (chosen ? "solar:record-circle-bold" : "solar:record-linear") : chosen ? "solar:check-square-bold" : "solar:stop-linear"} className={cn("h-5 w-5", chosen ? "fw-accent" : "fw-faint")} />
              <span className="fw-name fw-ink">{t(labelKey(reason))}</span>
            </button>
          );
        })}
      </div>
      <textarea
        value={note}
        maxLength={noteMaxLength}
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
