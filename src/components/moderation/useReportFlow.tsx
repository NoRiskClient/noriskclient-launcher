import { useState, type ReactNode } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import type { TFunction } from "i18next";
import { toast } from "../ui/GlobalToaster";
import { useConfirmDialog } from "../../hooks/useConfirmDialog";
import { translateApiError } from "../../utils/nrc-error-translations";
import { MobileSheet } from "../../mobile/MobileSheet";
import { Modal } from "../ui/Modal";
import { isMobile } from "../../lib/platform";
import { sendReport } from "../../services/moderation-service";
import { useBlockedPlayersStore } from "../../store/blocked-players-store";
import type { ReportTarget } from "../../lib/report-request";
import { PLAYER_REPORT_NOTE_MAX_LENGTH, PLAYER_REPORT_REASON_LABELS, PLAYER_REPORT_REASONS, type PlayerReportReason } from "../../types/report";
import { ReportForm } from "./ReportForm";

function ReportContainer({ title, onClose, children }: { title: string; onClose: () => void; children: ReactNode }) {
  if (isMobile) return <MobileSheet title={title} onClose={onClose}>{children}</MobileSheet>;
  return (
    <Modal title={title} titleIcon={<Icon icon="solar:flag-bold" className="h-5 w-5 text-red-400" />} onClose={onClose} width="sm">
      <div className="px-6 pb-5 pt-4">{children}</div>
    </Modal>
  );
}

function reportTitle(target: ReportTarget, t: TFunction): string {
  switch (target.kind) {
    case "message":
      return t("moderation.report_message_title");
    case "player":
      return t("moderation.report_player_title", { name: target.name });
    case "mcreal":
      return t(target.commentId ? "mcreal.report.comment_title" : "mcreal.report.post_title");
  }
}

export function useReportFlow() {
  const { t } = useTranslation();
  const { confirm, confirmDialog } = useConfirmDialog();
  const [target, setTarget] = useState<ReportTarget | null>(null);
  const blockPlayer = useBlockedPlayersStore((s) => s.block);
  const unblockPlayer = useBlockedPlayersStore((s) => s.unblock);

  const block = async (player: ReportTarget) => {
    const confirmed = await confirm({
      title: t("moderation.block_title", { name: player.name }),
      message: t("moderation.block_body", { name: player.name }),
      confirmText: t("moderation.block_action"),
      cancelText: t("common.cancel"),
      type: "danger",
      icon: "solar:forbidden-circle-bold",
    });
    if (!confirmed) return;
    try {
      await blockPlayer({ userId: player.accused, name: player.name });
      toast.success(t("moderation.blocked", { name: player.name }));
    } catch (error) {
      toast.error(translateApiError(error));
    }
  };

  const unblock = async (player: { userId: string; name: string }) => {
    try {
      await unblockPlayer(player.userId);
      toast.success(t("moderation.unblocked", { name: player.name }));
    } catch (error) {
      toast.error(translateApiError(error));
    }
  };

  const submit = async (reasons: string[], note: string) => {
    if (!target) return;
    try {
      await sendReport(target, reasons, note);
    } catch (error) {
      toast.error(translateApiError(error));
      return;
    }
    toast.success(t("mcreal.report.sent"));
    setTarget(null);
    await block(target);
  };

  const reportSheet = (
    <>
      {target && (
        <ReportContainer
          title={reportTitle(target, t)}
          onClose={() => setTarget(null)}
        >
          {target.kind === "player" ? (
            <ReportForm<PlayerReportReason>
              key="player"
              onSubmit={submit}
              options={PLAYER_REPORT_REASONS}
              labelKey={(reason) => PLAYER_REPORT_REASON_LABELS[reason]}
              single
              noteMaxLength={PLAYER_REPORT_NOTE_MAX_LENGTH}
            />
          ) : (
            <ReportForm key="message" onSubmit={submit} />
          )}
        </ReportContainer>
      )}
      {confirmDialog}
    </>
  );

  return { report: setTarget, reporting: target !== null, block, unblock, reportSheet };
}
