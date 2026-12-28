export function sortByRecentlyAdded<T extends { added_at_ms?: number | null }>(itemsInAddedOrder: T[]): T[] {
  return [...itemsInAddedOrder].reverse().sort((a, b) => (b.added_at_ms ?? 0) - (a.added_at_ms ?? 0));
}
