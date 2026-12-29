import { TILE_LAYOUT } from "./tileStyles";

const SKELETON_TILE_COUNT = 6;

export function ContentGridSkeleton() {
  return (
    <div className="grid grid-cols-1 lg:grid-cols-2 gap-3" aria-busy="true">
      {Array.from({ length: SKELETON_TILE_COUNT }, (_, index) => (
        <div key={index} className={`${TILE_LAYOUT} border-white/10 bg-black/20`}>
          <div className="h-14 w-14 flex-shrink-0 animate-pulse rounded-lg bg-white/5" />
          <div className="flex-1 space-y-2">
            <div className="h-3 w-2/5 animate-pulse rounded bg-white/10" />
            <div className="h-2.5 w-1/4 animate-pulse rounded bg-white/5" />
          </div>
        </div>
      ))}
    </div>
  );
}
