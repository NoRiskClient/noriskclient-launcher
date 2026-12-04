export type ReportTarget =
  | { kind: "message"; accused: string; name: string; messageId: string }
  | { kind: "player"; accused: string; name: string };

export interface ReportRequest {
  command: "report_chat_message" | "report_player";
  args: Record<string, unknown>;
}

export function reportRequest(target: ReportTarget, reasons: string[], note: string): ReportRequest {
  if (target.kind === "message") {
    return {
      command: "report_chat_message",
      args: { accused: target.accused, messageId: target.messageId, reasons, note },
    };
  }
  return { command: "report_player", args: { accused: target.accused, reason: reasons[0], note } };
}
