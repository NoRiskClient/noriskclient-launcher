import { useCallback, useEffect, useState } from "react";
import { toast } from "react-hot-toast";

import { findClipMedia, pickClipMedia, type ClipMediaFile, type ClipMediaKind } from "../../services/clip-service";
import { logError } from "../../utils/logging-utils";
import type { Translate } from "./editor/shared";
import { clipFailure } from "./useClipEngineEvents";

export function useClipMedia(files: { kind: ClipMediaKind; file: string }[], t: Translate) {
  const [paths, setPaths] = useState<Record<string, string | null>>({});
  const [picking, setPicking] = useState(false);
  const wanted = JSON.stringify(files.filter(({ file }) => !(file in paths)));

  useEffect(() => {
    let alive = true;
    for (const { kind, file } of JSON.parse(wanted) as typeof files) {
      findClipMedia(kind, file)
        .catch((e) => {
          logError(`Could not look for ${file}: ${e}`);
          return null;
        })
        .then((path) => {
          if (alive) setPaths((current) => ({ ...current, [file]: path }));
        });
    }
    return () => {
      alive = false;
    };
  }, [wanted]);

  const adopt = useCallback(
    async (work: () => Promise<ClipMediaFile | null>, use: (picked: ClipMediaFile) => void) => {
      setPicking(true);
      try {
        const picked = await work();
        if (!picked) return;
        setPaths((current) => ({ ...current, [picked.file]: picked.path }));
        use(picked);
      } catch (e) {
        logError(`Could not use that file: ${JSON.stringify(e)}`);
        toast.error(clipFailure(e, t));
      } finally {
        setPicking(false);
      }
    },
    [t],
  );

  const pick = useCallback(
    (kind: ClipMediaKind, filter: string, use: (picked: ClipMediaFile) => void) =>
      adopt(() => pickClipMedia(kind, filter), use),
    [adopt],
  );

  return { paths, picking, pick, adopt };
}
