const UNITS = [
  ["days", 24 * 60 * 60],
  ["hours", 60 * 60],
  ["minutes", 60],
  ["seconds", 1],
] as const;

type DurationUnit = (typeof UNITS)[number][0];
type DurationParts = Partial<Record<DurationUnit, number>>;

export function splitDuration(ms: number): DurationParts {
  let rest = Math.max(0, Math.floor(ms / 1000));
  const parts: DurationParts = {};
  for (const [unit, seconds] of UNITS) {
    const amount = Math.floor(rest / seconds);
    rest -= amount * seconds;
    if (amount > 0) parts[unit] = amount;
  }
  return Object.keys(parts).length > 0 ? parts : { seconds: 0 };
}

const SUFFIX: Record<DurationUnit, string> = {
  days: "d",
  hours: "h",
  minutes: "m",
  seconds: "s",
};

export function formatPlayTime(ms: number): string {
  const parts = splitDuration(ms);
  return UNITS.filter(([unit]) => parts[unit] !== undefined)
    .map(([unit]) => `${parts[unit]}${SUFFIX[unit]}`)
    .join(" ");
}
