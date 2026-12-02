import type { McRealPost } from "../types/mcreal";

export const MCREAL_ON_TIME_WINDOW_MS = 15 * 60 * 1000;

const toTimestamp = (date: string, time: string) => Date.parse(`${date}T${time.slice(0, 8)}Z`);

export function minutesLate(post: Pick<McRealPost, "uploadDate" | "uploadTime" | "mcRealDate" | "mcRealTime">): number {
  const late = toTimestamp(post.uploadDate, post.uploadTime) - toTimestamp(post.mcRealDate, post.mcRealTime);
  return late > MCREAL_ON_TIME_WINDOW_MS ? Math.floor(late / 60000) : 0;
}

export function formatLateness(minutes: number): string {
  const hours = Math.floor(minutes / 60);
  return hours > 0 ? `${hours}h ${minutes % 60}m` : `${minutes}m`;
}

export const uploadClock = (post: Pick<McRealPost, "uploadTime">) => post.uploadTime.slice(0, 5);

export const isLivePost = (post: Pick<McRealPost, "deleted" | "removed">) => !post.deleted && !post.removed;
