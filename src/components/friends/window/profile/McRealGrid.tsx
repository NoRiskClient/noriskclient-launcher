import type { McRealPost } from "../../../../types/mcreal";
import { McRealPicture } from "../../../mcreal/McRealMedia";

export function ProfileEmpty({ text }: { text: string }) {
  return <p className="fw-meta fw-faint px-6 py-10 text-center">{text}</p>;
}

export function McRealGrid({
  posts,
  empty,
  onOpen,
  columns = 3,
  gap = false,
}: {
  posts: McRealPost[];
  empty: string | null;
  onOpen: (post: McRealPost) => void;
  columns?: number;
  gap?: boolean;
}) {
  if (posts.length === 0) return empty ? <ProfileEmpty text={empty} /> : null;
  return (
    <div className={gap ? "grid gap-2" : "grid gap-0.5 pt-0.5"} style={{ gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))` }}>
      {posts.map((post) => (
        <button key={post.id} type="button" onClick={() => onOpen(post)} className={gap ? "themed-radius relative aspect-[3/4] overflow-hidden bg-black/40 transition-transform hover:scale-[1.02]" : "relative aspect-[3/4] overflow-hidden bg-black/40"}>
          <McRealPicture post={post} slot="primary" locked={false} />
          <span className="fw-meta fw-num absolute bottom-1 left-1.5 text-white [text-shadow:0_1px_4px_rgba(0,0,0,0.7)]">
            {post.mcRealDate.slice(5).split("-").reverse().join(".")}
          </span>
        </button>
      ))}
    </div>
  );
}

