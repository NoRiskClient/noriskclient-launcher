export type SnowQuality = "low" | "medium" | "high";

const COUNTS: Record<SnowQuality, number> = { low: 24, medium: 45, high: 80 };
const PHONE_SHARE = 0.5;

export interface Snowflake {
  x: number;
  size: number;
  opacity: number;
  duration: number;
  delay: number;
  swayDuration: number;
}

export const snowflakeCount = (quality: SnowQuality, onPhone: boolean) =>
  Math.round(COUNTS[quality] * (onPhone ? PHONE_SHARE : 1));

const between = (min: number, max: number, roll: number) => min + (max - min) * roll;

export function createSnowflakes(count: number, random: () => number): Snowflake[] {
  return Array.from({ length: count }, () => {
    const pace = random();
    const duration = between(14, 28, pace);
    return {
      x: between(0, 100, random()),
      size: between(10, 34, random()),
      opacity: between(0.3, 0.8, random()),
      duration,
      delay: -between(0, 0.999, random()) * duration,
      swayDuration: between(3, 6, pace),
    };
  });
}
