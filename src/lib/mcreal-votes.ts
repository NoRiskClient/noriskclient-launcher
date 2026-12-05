export type Vote = boolean | null;

interface Votable {
  likes: number;
  dislikes: number;
  myVote: Vote;
}

export function nextVote(current: Vote, pressed: "up" | "down"): Vote {
  const wanted = pressed === "up";
  return current === wanted ? null : wanted;
}

export function withVote<T extends Votable>(item: T, vote: Vote): T {
  const likes = item.likes - (item.myVote === true ? 1 : 0) + (vote === true ? 1 : 0);
  const dislikes = item.dislikes - (item.myVote === false ? 1 : 0) + (vote === false ? 1 : 0);
  return { ...item, likes, dislikes, myVote: vote };
}

export const score = (item: { likes: number; dislikes: number }) => item.likes - item.dislikes;
