export function holdPausedLogs<T extends { processId: string }>(
  shown: T[],
  live: T[],
  maxEntries: number,
): T[] {
  if (live.length === 0 || shown[0]?.processId !== live[0].processId) return live;
  if (shown[shown.length - 1] === live[live.length - 1]) return shown;

  const keptFrom = shown.indexOf(live[0]);
  if (keptFrom === -1 || keptFrom + live.length > maxEntries) return shown;
  return shown.slice(0, keptFrom).concat(live);
}
