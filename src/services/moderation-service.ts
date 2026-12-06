import { invoke } from "@tauri-apps/api/core";
import { reportRequest, type ReportTarget } from "../lib/report-request";
import type { BlockedPlayer } from "../types/report";

export const sendReport = (target: ReportTarget, reasons: string[], note: string): Promise<void> => {
  const { command, args } = reportRequest(target, reasons, note);
  return invoke(command, args);
};

export const blockPlayer = (player: string): Promise<void> => invoke("block_player", { player });

export const unblockPlayer = (player: string): Promise<void> => invoke("unblock_player", { player });

export const getBlockedPlayers = (): Promise<BlockedPlayer[]> => invoke("get_blocked_players");
