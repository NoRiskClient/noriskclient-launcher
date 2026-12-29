import { create } from "zustand";
import { deleteMcRealPost, getMcRealFeed, getMcRealMe, voteMcRealPost } from "../services/mcreal-service";
import { isLivePost } from "../lib/mcreal";
import { freshenFeed, mergeFeedPage, opensOnDiscovery } from "../lib/mcreal-feed";
import { nextVote, withVote } from "../lib/mcreal-votes";
import type { McRealFeed, McRealMe, McRealPost, McRealSort } from "../types/mcreal";
import { accountScope, createScope, forgetOnSwitch } from "../lib/account-scope";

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
  reelIndex: number;

  refresh: () => Promise<void>;
  revisit: () => Promise<void>;
  loadMe: () => Promise<void>;
  loadMore: () => Promise<void>;
  rememberReelIndex: (index: number) => void;
  chooseFeed: (feed: McRealFeed) => Promise<void>;
  chooseSort: (sort: McRealSort) => Promise<void>;
  votePost: (postId: string, pressed: "up" | "down") => Promise<void>;
  deletePost: (postId: string) => Promise<void>;
  countComments: (postId: string, delta: number) => void;
}

export const findMcRealPost = (state: Pick<McRealState, "posts" | "me">, postId: string) =>
  state.posts.find((post) => post.id === postId) ?? state.me?.todaysPosts.find((post) => post.id === postId);

export const canSeeOthers = (me: McRealMe | null) => !!me?.todaysPosts.some(isLivePost);

export const useMcRealStore = create<McRealState>((set, get) => {
  const requests = createScope();
  const firstPages = new Map<string, { posts: McRealPost[]; hasMore: boolean }>();

  const findPost = (postId: string) => findMcRealPost(get(), postId);

  const updatePost = (postId: string, change: (post: McRealPost) => McRealPost) => {
    for (const [key, cached] of firstPages) {
      firstPages.set(key, { ...cached, posts: cached.posts.map((post) => (post.id === postId ? change(post) : post)) });
    }
    set((state) => ({
      posts: state.posts.map((post) => (post.id === postId ? change(post) : post)),
      me: state.me && {
        ...state.me,
        todaysPosts: state.me.todaysPosts.map((post) => (post.id === postId ? change(post) : post)),
      },
    }));
  };

  const fetchPage = async (page: number): Promise<void> => {
    const isLatest = requests.begin();
    const replace = page === 0;
    const { feed, sort, feedChosen } = get();
    const key = `${feed}:${sort}`;
    const cached = replace ? firstPages.get(key) : undefined;
    set({ loading: true, error: null, ...(replace ? { posts: cached?.posts ?? [], page: 0, hasMore: cached?.hasMore ?? true, reelIndex: 0 } : {}) });
    try {
      const posts = await getMcRealFeed(feed, sort, page);
      if (!isLatest()) return;
      if (replace && opensOnDiscovery({ feed, chosenByUser: feedChosen, firstPageEmpty: posts.length === 0 })) {
        set({ feed: "discovery" });
        return fetchPage(0);
      }
      if (replace) firstPages.set(key, { posts, hasMore: posts.length >= PAGE_SIZE });
      set((state) => ({
        posts: mergeFeedPage(state.posts, posts, replace),
        page,
        hasMore: posts.length >= PAGE_SIZE,
        loading: false,
      }));
    } catch (error) {
      if (isLatest()) set({ loading: false, error: String(error) });
    }
  };

  accountScope.onChange(() => {
    requests.begin();
    firstPages.clear();
  });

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
    reelIndex: 0,

    refresh: async () => {
      const isCurrent = accountScope.guard();
      const [me] = await Promise.allSettled([getMcRealMe(), fetchPage(0)]);
      if (!isCurrent()) return;
      if (me.status === "fulfilled") set({ me: me.value });
      else if (!get().error) set({ error: String(me.reason) });
    },

    revisit: async () => {
      if (get().posts.length === 0) return get().refresh();
      const isCurrent = accountScope.guard();
      const { feed, sort } = get();
      const [me, firstPage] = await Promise.allSettled([getMcRealMe(), getMcRealFeed(feed, sort, 0)]);
      if (!isCurrent()) return;
      if (me.status === "fulfilled") set({ me: me.value });
      if (firstPage.status === "fulfilled" && feed === get().feed && sort === get().sort) {
        set((state) => ({ posts: freshenFeed(state.posts, firstPage.value) }));
      }
    },

    loadMe: async () => {
      const setCurrent = accountScope.untilNext(set);
      try {
        setCurrent({ me: await getMcRealMe() });
      } catch {}
    },

    rememberReelIndex: (index) => set({ reelIndex: index }),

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

forgetOnSwitch(useMcRealStore, ["sort"]);
