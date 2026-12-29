export function keepUnchanged<T extends { id: string }>(shown: T[], loaded: T[]): T[] {
  const shownById = new Map(shown.map((entry) => [entry.id, entry]));
  const merged = loaded.map((entry) => {
    const known = shownById.get(entry.id);
    return known && JSON.stringify(known) === JSON.stringify(entry) ? known : entry;
  });
  const sameList = merged.length === shown.length && merged.every((entry, index) => entry === shown[index]);
  return sameList ? shown : merged;
}

export function keepSameSelection(selected: string[], wanted: string[]): string[] {
  const isSame = selected.length === wanted.length && wanted.every((entry, index) => entry === selected[index]);
  return isSame ? selected : wanted;
}
