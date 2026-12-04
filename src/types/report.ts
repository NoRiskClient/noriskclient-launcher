export type ReportReason =
  | "OBSCENITY"
  | "HATE_SPEECH"
  | "COPYRIGHT_INFRINGEMENT"
  | "PRIVACY_VIOLATION"
  | "SPAM_OR_FRAUD"
  | "INAPPROPRIATE_FOR_MINORS"
  | "OTHER";

export const REPORT_REASONS: ReportReason[] = [
  "OBSCENITY",
  "HATE_SPEECH",
  "COPYRIGHT_INFRINGEMENT",
  "PRIVACY_VIOLATION",
  "SPAM_OR_FRAUD",
  "INAPPROPRIATE_FOR_MINORS",
  "OTHER",
];

export const REPORT_NOTE_MAX_LENGTH = 200;

export type PlayerReportReason =
  | "INAPPROPRIATE_NAME"
  | "INAPPROPRIATE_SKIN"
  | "INAPPROPRIATE_COSMETIC"
  | "HATE_SPEECH"
  | "HARASSMENT"
  | "CHEATING"
  | "SPAM_OR_FRAUD"
  | "OTHER";

export const PLAYER_REPORT_REASON_LABELS: Record<PlayerReportReason, string> = {
  INAPPROPRIATE_NAME: "moderation.player_reason.INAPPROPRIATE_NAME",
  INAPPROPRIATE_SKIN: "moderation.player_reason.INAPPROPRIATE_SKIN",
  INAPPROPRIATE_COSMETIC: "moderation.player_reason.INAPPROPRIATE_COSMETIC",
  HATE_SPEECH: "mcreal.report.reason.HATE_SPEECH",
  HARASSMENT: "moderation.player_reason.HARASSMENT",
  CHEATING: "moderation.player_reason.CHEATING",
  SPAM_OR_FRAUD: "mcreal.report.reason.SPAM_OR_FRAUD",
  OTHER: "mcreal.report.reason.OTHER",
};

export const PLAYER_REPORT_REASONS = Object.keys(PLAYER_REPORT_REASON_LABELS) as PlayerReportReason[];

export const PLAYER_REPORT_NOTE_MAX_LENGTH = 1000;

export interface BlockedPlayer {
  userId: string;
  name: string | null;
}
