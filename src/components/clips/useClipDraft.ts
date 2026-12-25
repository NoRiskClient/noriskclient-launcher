import { useCallback, useEffect, useRef, useState } from "react";

import { forgetClipDraft, saveClipDraft } from "../../services/clip-service";
import { logWarn } from "../../utils/logging-utils";
import { packDraft, readDraft } from "./editor/draft";

const SAVE_AFTER_MS = 800;

interface Options<T> {
  path: string;
  duration: number;
  found: unknown;
  doc: T;
  ready: boolean;
  dirty: boolean;
  restore: (doc: T) => void;
}

export function useClipDraft<T>({ path, duration, found, doc, ready, dirty, restore }: Options<T>) {
  const opened = useRef(false);
  const touched = useRef(false);
  const stored = useRef(found !== null);
  const written = useRef<T | null>(null);
  const queue = useRef<Promise<unknown>>(Promise.resolve());
  const [resumed, setResumed] = useState(false);

  const enqueue = useCallback((work: () => Promise<void>) => {
    const next = queue.current.then(work);
    queue.current = next.catch((e) => logWarn(`Could not update the clip draft: ${e}`));
    return next;
  }, []);

  const write = useCallback(
    () =>
      enqueue(async () => {
        if (written.current === doc) return;
        stored.current = true;
        await saveClipDraft(path, packDraft(doc, duration));
        written.current = doc;
      }),
    [doc, duration, enqueue, path],
  );

  const forget = useCallback(
    () =>
      enqueue(async () => {
        if (!stored.current) return;
        await forgetClipDraft(path);
        stored.current = false;
        written.current = null;
      }),
    [enqueue, path],
  );

  useEffect(() => {
    if (!ready || opened.current) return;
    opened.current = true;
    const draft = readDraft(found, duration, doc);
    if (!draft) return;
    touched.current = true;
    restore(draft);
    setResumed(true);
  }, [doc, duration, found, ready, restore]);

  useEffect(() => {
    if (dirty) {
      const timer = window.setTimeout(() => {
        touched.current = true;
        void write().catch(() => {});
      }, SAVE_AFTER_MS);
      return () => window.clearTimeout(timer);
    }
    if (!touched.current) return;
    setResumed(false);
    void forget().catch(() => {});
  }, [dirty, forget, write]);

  const keep = useCallback(() => (dirty ? write() : queue.current.then(() => {})), [dirty, write]);
  const dismiss = useCallback(() => setResumed(false), []);

  return { resumed, dismiss, keep };
}
