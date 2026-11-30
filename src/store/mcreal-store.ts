import { create } from "zustand";
import { deleteMcRealPost, getMcRealFeed, getMcRealMe, voteMcRealPost } from "../services/mcreal-service";
import { isLivePost } from "../lib/mcreal";
import { createLatestRequestGuard, mergeFeedPage, opensOnDiscovery } from "../lib/mcreal-feed";
import { nextVote, withVote } from "../lib/mcreal-votes";
import type { McRealFeed, McRealMe, McRealPost, McRealSort } from "../types/mcreal";

const PAGE_SIZE = 10;

interface McRealState {
  me: McRealMe | null;
  feed: McRealFeed;
  feedChosen: boolean;
  sort: McRealSort;
  posts: McRealPost[];
  page: number;
  hasMore: boolean;
  loading: boolean;
  error: string | null;

  refresh: () => Promise<void>;
  loadMore: () => Promise<void>;
  chooseFeed: (feed: McRealFeed) => Promise<void>;
  chooseSort: (sort: McRealSort) => Promise<void>;
  votePost: (postId: string, pressed: "up" | "down") => Promise<void>;
  deletePost: (postId: string) => Promise<void>;
  countComments: (postId: string, delta: number) => void;
}

export const canSeeOthers = (me: McRealMe | null) => !!me?.todaysPosts.some(isLivePost);

export const useMcRealStore = create<McRealState>((set, get) => {
  const requests = createLatestRequestGuard();

  const findPost = (postId: string) =>
    get().posts.find((post) => post.id === postId) ?? get().me?.todaysPosts.find((post) => post.id === postId);

  const updatePost = (postId: string, change: (post: McRealPost) => McRealPost) =>
    set((state) => ({
      posts: state.posts.map((post) => (post.id === postId ? change(post) : post)),
      me: state.me && {
        ...state.me,
        todaysPosts: state.me.todaysPosts.map((post) => (post.id === postId ? change(post) : post)),
      },
    }));

  const fetchPage = async (page: number): Promise<void> => {
    const request = requests.begin();
    const replace = page === 0;
    const { feed, sort, feedChosen } = get();
    set({ loading: true, error: null, ...(replace ? { posts: [], page: 0, hasMore: true } : {}) });
    try {
      const posts = await getMcRealFeed(feed, sort, page);
      if (!requests.isCurrent(request)) return;
      if (replace && opensOnDiscovery({ feed, chosenByUser: feedChosen, firstPageEmpty: posts.length === 0 })) {
        set({ feed: "discovery" });
        return fetchPage(0);
      }
      set((state) => ({
        posts: mergeFeedPage(state.posts, posts, replace),
        page,
        hasMore: posts.length >= PAGE_SIZE,
        loading: false,
      }));
    } catch (error) {
      if (requests.isCurrent(request)) set({ loading: false, error: String(error) });
    }
  };

  return {
    me: null,
    feed: "friends",
    feedChosen: false,
    sort: "NEWEST",
    posts: [],
    page: 0,
    hasMore: true,
    loading: false,
    error: null,

    refresh: async () => {
      const [me] = await Promise.allSettled([getMcRealMe(), fetchPage(0)]);
      if (me.status === "fulfilled") set({ me: me.value });
      else if (!get().error) set({ error: String(me.reason) });
    },

    loadMore: async () => {
      const { loading, hasMore, page } = get();
      if (!loading && hasMore) await fetchPage(page + 1);
    },

    chooseFeed: async (feed) => {
      if (feed === get().feed && get().feedChosen) return;
      set({ feed, feedChosen: true });
      await fetchPage(0);
    },

    chooseSort: async (sort) => {
      if (sort === get().sort) return;
      set({ sort });
      await fetchPage(0);
    },

    votePost: async (postId, pressed) => {
      const before = findPost(postId);
      if (!before) return;
      const vote = nextVote(before.myVote, pressed);
      updatePost(postId, (post) => withVote(post, vote));
      try {
        await voteMcRealPost(postId, vote);
      } catch (error) {
        updatePost(postId, () => before);
        throw error;
      }
    },

    deletePost: async (postId) => {
      await deleteMcRealPost(postId);
      updatePost(postId, (post) => ({ ...post, deleted: true }));
    },

    countComments: (postId, delta) =>
      updatePost(postId, (post) => ({ ...post, commentCount: Math.max(0, post.commentCount + delta) })),
  };
});
