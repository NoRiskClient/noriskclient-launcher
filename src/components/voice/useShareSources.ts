import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { mergeSources, type ShareSource } from "../../lib/share";

const REFRESH_MS = 3_000;

export function useShareSources(enabled: boolean) {
  const [sources, setSources] = useState<ShareSource[] | null>(null);
  const [thumbnails, setThumbnails] = useState<Record<string, string | null>>({});

  useEffect(() => {
    if (!enabled) return;
    let isOver = false;
    let timer: ReturnType<typeof setTimeout>;
    let newest: ShareSource[] = [];
    let isLoading = false;
    const requested = new Set<string>();

    const nextId = () => newest.find((source) => !requested.has(source.id))?.id;

    const loadThumbnails = async () => {
      if (isLoading) return;
      isLoading = true;
      for (let id = nextId(); id && !isOver; id = nextId()) {
        const source = id;
        requested.add(source);
        const image = await invoke<string | null>("share_thumbnail", { source }).catch(() => null);
        if (!isOver) setThumbnails((old) => ({ ...old, [source]: image }));
      }
      isLoading = false;
    };

    const refresh = async () => {
      const listed = await invoke<ShareSource[]>("share_sources").catch(() => null);
      if (isOver) return;
      setSources((shown) => (listed ? mergeSources(shown ?? [], listed) : (shown ?? [])));
      timer = setTimeout(refresh, REFRESH_MS);
      newest = listed ?? newest;
      void loadThumbnails();
    };

    void refresh();
    return () => {
      isOver = true;
      clearTimeout(timer);
    };
  }, [enabled]);

  return { sources, thumbnails };
}
