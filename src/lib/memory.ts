import type { FullMemory } from "../types/crash-analysis";

const GB = 1024;
const CRASH_RAISE_MB = 2 * GB;
const CRASH_MIN_MB = 4 * GB;
const HIGH_MEMORY_SHARE = 0.75;

export function formatGb(mb: number): string {
  const gb = mb / GB;
  return `${Number.isInteger(gb) ? gb : gb.toFixed(1)} GB`;
}

export const leavesLittleMemory = (mb: number, systemMb: number): boolean => mb > systemMb * HIGH_MEMORY_SHARE;

export function memoryAfterCrash(full: FullMemory, currentMb: number, defaultMb: number, systemMb: number): number | null {
  if (full === "pc") return defaultMb < currentMb ? defaultMb : null;
  const half = Math.round(systemMb / GB / 2) * GB;
  const suggestion = Math.min(Math.max(currentMb + CRASH_RAISE_MB, CRASH_MIN_MB), half);
  return suggestion > currentMb ? suggestion : null;
}
