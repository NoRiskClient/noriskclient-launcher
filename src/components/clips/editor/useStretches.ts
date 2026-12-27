import { useCallback, useRef, useState, type RefObject } from "react";

import type { Span } from "../../../services/clip-service";
import { SNAP_PIXELS, snapOffset, type TimeView } from "./shared";
import { freeStretch, movedStretch, ordered, type BarEdge } from "./stretches";
import { useWindowDrag } from "./useWindowDrag";

interface StretchDrag {
  index: number;
  edge: BarEdge;
  fromX: number;
  width: number;
  origin: Span;
  view: TimeView;
  shown: TimeView;
}

const TOGETHER = () => "";

interface Stage {
  start: number;
  end: number;
  view: TimeView;
  edges: number[];
  at: () => number;
  scaleRef: RefObject<HTMLDivElement | null>;
  shown?: () => TimeView;
  group?: (entry: Span) => string;
  pull?: (origin: Span, edge: BarEdge, by: number, shown: TimeView) => number;
}

export function useStretches<T extends Span>({
  start,
  end,
  view,
  edges,
  at,
  scaleRef,
  shown = () => view,
  group = TOGETHER,
  pull = (_, __, by) => by,
}: Stage) {
  const [list, setList] = useState<T[]>([]);
  const [chosen, setChosen] = useState<number | null>(null);
  const [drag, setDrag] = useState<StretchDrag | null>(null);
  const latest = useRef<T[]>([]);

  const commit = useCallback((next: T[]) => {
    latest.current = next;
    setList(next);
  }, []);

  const edit = useCallback(
    (index: number, patch: Partial<T>) =>
      commit(latest.current.map((entry, at) => (at === index ? { ...entry, ...patch } : entry))),
    [commit],
  );

  const add = useCallback(
    (seed: Omit<T, keyof Span>, seconds?: number, lead = 0): T | null => {
      const kind = group(seed as unknown as Span);
      const alike = latest.current.filter((entry) => group(entry) === kind);
      const place = (from: number) => freeStretch(alike, view, from, start, end, seconds);
      const free = place(at() - lead) ?? place(at());
      if (!free) return null;
      const made = { ...seed, ...free } as T;
      const next = ordered([...latest.current, made]);
      commit(next);
      setChosen(next.indexOf(made));
      return made;
    },
    [at, commit, end, group, start, view],
  );

  const drop = useCallback(
    (index: number) => {
      commit(latest.current.filter((_, at) => at !== index));
      setChosen(null);
    },
    [commit],
  );

  const restore = useCallback(
    (saved: T[]) => {
      commit(group === TOGETHER ? ordered(saved) : saved);
      setChosen((current) => (current !== null && current < saved.length ? current : null));
    },
    [commit, group],
  );

  const grab = (index: number, edge: BarEdge, event: { clientX: number }) => {
    const entry = latest.current[index];
    const width = scaleRef.current?.getBoundingClientRect().width ?? 0;
    if (!entry || width <= 0) return;
    setChosen(index);
    setDrag({ index, edge, fromX: event.clientX, width, origin: entry, view, shown: shown() });
  };

  useWindowDrag(
    drag,
    (event, { index, edge, fromX, width, origin, view, shown }) => {
      const by = pull(origin, edge, ((event.clientX - fromX) / width) * shown.length, shown);
      const targets = event.shiftKey ? [] : edges.map(view.toView);
      const reach = (SNAP_PIXELS / width) * shown.length;
      const alike = latest.current.filter((entry) => group(entry) === group(origin));
      const moved = movedStretch(alike, alike.indexOf(latest.current[index]), origin, edge, by, view, (moving) =>
        snapOffset(moving, targets, reach),
      );
      edit(index, moved as Partial<T>);
    },
    () => setDrag(null),
  );

  const picked = chosen === null ? null : (list[chosen] ?? null);

  return { list, chosen, setChosen, picked, add, edit, drop, grab, restore };
}
