import { useCallback, useEffect, useState } from "react";
import { toast } from "react-hot-toast";

import {
  findClipMedia,
  pickClipMedia,
  type ClipMediaFile,
  type ClipMediaKind,
  type ClipMotion,
  type FoundClipMedia,
} from "../../services/clip-service";
import { logError } from "../../utils/logging-utils";
import type { Translate } from "./editor/shared";
import { clipFailure } from "./useClipEngineEvents";

export function useClipMedia(files: { kind: ClipMediaKind; file: string }[], t: Translate) {
  const [paths, setPaths] = useState<Record<string, string | null>>({});
  const [motions, setMotions] = useState<Record<string, ClipMotion>>({});
  const [picking, setPicking] = useState(false);
  const wanted = JSON.stringify(files.filter(({ file }) => !(file in paths)));

  const keep = useCallback((file: string, media: FoundClipMedia | null) => {
    const motion = media?.motion;
    if (motion) setMotions((current) => ({ ...current, [file]: motion }));
    setPaths((current) => ({ ...current, [file]: media?.path ?? null }));
  }, []);

  useEffect(() => {
    let alive = true;
    for (const { kind, file } of JSON.parse(wanted) as typeof files) {
      findClipMedia(kind, file)
        .catch((e) => {
          logError(`Could not look for ${file}: ${e}`);
          return null;
        })
        .then((media) => {
          if (alive) keep(file, media);
        });
    }
    return () => {
      alive = false;
    };
  }, [keep, wanted]);

  const adopt = useCallback(
    async (work: () => Promise<ClipMediaFile | null>, use: (picked: ClipMediaFile) => void) => {
      setPicking(true);
      try {
        const picked = await work();
        if (!picked) return;
        keep(picked.file, picked);
        use(picked);
      } catch (e) {
        logError(`Could not use that file: ${JSON.stringify(e)}`);
        toast.error(clipFailure(e, t));
      } finally {
        setPicking(false);
      }
    },
    [keep, t],
  );

  const pick = useCallback(
    (kind: ClipMediaKind, filter: string, use: (picked: ClipMediaFile) => void) =>
      adopt(() => pickClipMedia(kind, filter), use),
    [adopt],
  );

  return { paths, motions, picking, pick, adopt };
}
