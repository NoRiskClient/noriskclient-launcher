import { invoke } from "@tauri-apps/api/core";
import type {
  McRealComment,
  McRealCommentPage,
  McRealFeed,
  McRealImageFile,
  McRealImageSlot,
  McRealMe,
  McRealPost,
  McRealSort,
} from "../types/mcreal";
import type { Vote } from "../lib/mcreal-votes";
import type { ReportReason } from "../types/report";

export const getMcRealMe = (): Promise<McRealMe> =>
  invoke("mcreal_get_me", { zoneId: Intl.DateTimeFormat().resolvedOptions().timeZone });

export const getMcRealFeed = (feed: McRealFeed, sort: McRealSort, page: number): Promise<McRealPost[]> =>
  invoke("mcreal_get_feed", { feed, sort, page });

export const getMcRealPostImage = (postId: string, slot: McRealImageSlot): Promise<McRealImageFile> =>
  invoke("mcreal_get_post_image", { postId, slot });

export const voteMcRealPost = (postId: string, vote: Vote): Promise<void> => invoke("mcreal_vote_post", { postId, vote });

export const deleteMcRealPost = (postId: string): Promise<void> => invoke("mcreal_delete_post", { postId });

export const getMcRealComments = (postId: string, page: number, threadId: string | null): Promise<McRealCommentPage> =>
  invoke("mcreal_get_comments", { postId, page, threadId });

export const addMcRealComment = (postId: string, text: string, threadId: string | null): Promise<McRealComment> =>
  invoke("mcreal_add_comment", { postId, text, threadId });

export const deleteMcRealComment = (commentId: string): Promise<void> => invoke("mcreal_delete_comment", { commentId });

export const voteMcRealComment = (commentId: string, vote: Vote): Promise<void> =>
  invoke("mcreal_vote_comment", { commentId, vote });

export const reportMcReal = (
  accused: string,
  postId: string,
  commentId: string | null,
  reasons: ReportReason[],
  note: string,
): Promise<void> => invoke("mcreal_report", { accused, postId, commentId, reasons, note });
