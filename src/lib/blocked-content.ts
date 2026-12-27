import { normalizeUuid } from "./uuid.ts";

export function withoutBlocked<T extends { author: string }>(items: T[], blocked: { userId: string }[]): T[] {
  if (blocked.length === 0) return items;
  const hidden = new Set(blocked.map((player) => normalizeUuid(player.userId)));
  return items.filter((item) => !hidden.has(normalizeUuid(item.author)));
}
