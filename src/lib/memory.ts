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

const HEAP_ARG = /^(-Xmx|-XX:MaxHeapSize=|-Xms|-XX:InitialHeapSize=)(\d+)([kKmMgGtT]?)$/;
const MAX_HEAP_FLAGS = ["-Xmx", "-XX:MaxHeapSize="];
const UNIT_BYTES: Record<string, number> = { "": 1, k: 1024, m: 1024 ** 2, g: 1024 ** 3, t: 1024 ** 4 };

function readHeapArg(arg: string) {
  const match = HEAP_ARG.exec(arg);
  if (!match) return null;
  const [, flag, amount, unit] = match;
  return { flag, mb: Math.round((Number(amount) * UNIT_BYTES[unit.toLowerCase()]) / UNIT_BYTES.m), isMax: MAX_HEAP_FLAGS.includes(flag) };
}

export function maxHeapOf(jvmArgs: string): number | null {
  const sizes = jvmArgs.split(/\s+/).map(readHeapArg).filter((heap) => heap?.isMax);
  return sizes.pop()?.mb ?? null;
}

export function withMaxHeap(jvmArgs: string, maxMb: number): string {
  return jvmArgs.replace(/\S+/g, (arg) => {
    const heap = readHeapArg(arg);
    return heap && (heap.isMax || heap.mb > maxMb) ? `${heap.flag}${maxMb}M` : arg;
  });
}
