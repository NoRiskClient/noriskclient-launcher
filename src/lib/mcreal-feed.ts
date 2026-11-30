import type { McRealFeed } from "../types/mcreal";

export function mergeFeedPage<T extends { id: string }>(shown: T[], page: T[], replace: boolean): T[] {
  if (replace) return page;
  const alreadyShown = new Set(shown.map((post) => post.id));
  return [...shown, ...page.filter((post) => !alreadyShown.has(post.id))];
}

export function createLatestRequestGuard() {
  let latest = 0;
  return {
    begin: () => ++latest,
    isCurrent: (request: number) => request === latest,
  };
}

interface FeedOpening {
  feed: McRealFeed;
  chosenByUser: boolean;
  firstPageEmpty: boolean;
}

export const opensOnDiscovery = ({ feed, chosenByUser, firstPageEmpty }: FeedOpening) =>
  feed === "friends" && !chosenByUser && firstPageEmpty;

export function freshenFeed<T extends { id: string }>(shown: T[], firstPage: T[]): T[] {
  if (shown.length === 0) return firstPage;
  const fresh = new Map(firstPage.map((post) => [post.id, post]));
  return shown.map((post) => fresh.get(post.id) ?? post);
}
