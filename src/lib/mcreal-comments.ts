export const COMMENT_MAX_LENGTH = 150;

const characters = (text: string) => Array.from(text).length;

export const replyThreadOf = (comment: { id: string; parentId: string | null }) => comment.parentId ?? comment.id;

export const remainingCharacters = (text: string) => COMMENT_MAX_LENGTH - characters(text.trim());

export const canSendComment = (text: string) => text.trim().length > 0 && remainingCharacters(text) >= 0;

export function mergeComments<T extends { id: string }>(shown: T[], incoming: T[], placement: "prepend" | "append"): T[] {
  const known = new Set(shown.map((comment) => comment.id));
  const fresh = incoming.filter((comment) => !known.has(comment.id));
  return placement === "prepend" ? [...fresh, ...shown] : [...shown, ...fresh];
}

export const commentsRemovedWith = (comment: { parentId: string | null; replies: number }) =>
  comment.parentId ? 1 : 1 + comment.replies;
