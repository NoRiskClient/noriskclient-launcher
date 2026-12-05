export type AdPauses = Record<string, number>;

export function pauseSlots(pauses: AdPauses, slots: readonly string[], until: number): AdPauses {
  const next = { ...pauses };
  for (const slot of slots) next[slot] = until;
  return next;
}

export const resumeAll = (): AdPauses => ({});

export function resumeSlot(pauses: AdPauses, slot: string): AdPauses {
  const { [slot]: _ended, ...rest } = pauses;
  return rest;
}

export function isPaused(pauses: AdPauses, slot: string, now: number): boolean {
  return (pauses[slot] ?? 0) > now;
}

export function nextResume(pauses: AdPauses, now: number): number | null {
  const running = Object.values(pauses).filter((until) => until > now);
  return running.length > 0 ? Math.min(...running) : null;
}

export function readPauses(raw: string | null, now: number, legacySlots: readonly string[] = []): AdPauses {
  if (!raw) return {};
  let value: unknown;
  try {
    value = JSON.parse(raw);
  } catch {
    return {};
  }
  if (typeof value === "number") return value > now ? pauseSlots({}, legacySlots, value) : {};
  if (!value || typeof value !== "object") return {};
  return dropEnded(value as Record<string, unknown>, now);
}

export function dropEnded(pauses: Record<string, unknown>, now: number): AdPauses {
  return Object.fromEntries(
    Object.entries(pauses).filter((entry): entry is [string, number] => typeof entry[1] === "number" && entry[1] > now),
  );
}
