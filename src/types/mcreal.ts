export type McRealFeed = "friends" | "discovery" | "partners";

export type McRealSort = "NEWEST" | "OLDEST" | "MOST_LIKES" | "MOST_DISLIKES" | "BEST_RATING" | "STREAK";

export type McRealImageSlot = "primary" | "secondary";

export interface McRealPost {
  id: string;
  author: string;
  authorName: string | null;
  title: string | null;
  serverIp: string | null;
  friendsOnly: boolean;
  region: string;
  uploadDate: string;
  uploadTime: string;
  mcRealDate: string;
  mcRealTime: string;
  hasVideo: boolean;
  removed: boolean;
  deleted: boolean;
  likes: number;
  dislikes: number;
  myVote: boolean | null;
  commentCount: number;
}

export interface McRealPunishment {
  reason: string;
  duration: string;
  since: string;
}

export interface McRealMe {
  region: string;
  streakDays: number;
  todaysPosts: McRealPost[];
  punishment: McRealPunishment | null;
}

export interface McRealImageFile {
  path: string;
  blurred: boolean;
}

export const MCREAL_FEEDS: McRealFeed[] = ["friends", "discovery", "partners"];

export const MCREAL_SORTS: McRealSort[] = ["NEWEST", "OLDEST", "MOST_LIKES", "MOST_DISLIKES", "BEST_RATING", "STREAK"];

export interface McRealComment {
  id: string;
  postId: string;
  author: string;
  authorName: string | null;
  text: string;
  time: string;
  parentId: string | null;
  replies: number;
  likes: number;
  dislikes: number;
  myVote: boolean | null;
}

export interface McRealCommentPage {
  threadsTotal: number;
  allTotal: number;
  comments: McRealComment[];
}

export type McRealReportReason =
  | "OBSCENITY"
  | "HATE_SPEECH"
  | "COPYRIGHT_INFRINGEMENT"
  | "PRIVACY_VIOLATION"
  | "SPAM_OR_FRAUD"
  | "INAPPROPRIATE_FOR_MINORS"
  | "OTHER";

export const MCREAL_REPORT_REASONS: McRealReportReason[] = [
  "OBSCENITY",
  "HATE_SPEECH",
  "COPYRIGHT_INFRINGEMENT",
  "PRIVACY_VIOLATION",
  "SPAM_OR_FRAUD",
  "INAPPROPRIATE_FOR_MINORS",
  "OTHER",
];

export const MCREAL_REPORT_NOTE_MAX_LENGTH = 200;
