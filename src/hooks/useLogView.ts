import { useCallback, useEffect, useRef, useState } from "react";
import {
  getLogViewRows,
  getLogViewStatus,
  getLogViewText,
  type LogViewFilter,
  type LogViewRow,
  type LogViewStatus,
} from "../services/process-service";
import { logError } from "../utils/logging-utils";
import { parseErrorMessage } from "../utils/error-utils";

const PAGE_ROWS = 200;
const MAX_PAGES = 60;
const POLL_INTERVAL_MS = 700;

interface Page {
  rows: LogViewRow[];
  end: number;
}

function sameStatus(a: LogViewStatus | null, b: LogViewStatus): boolean {
  return (
    a !== null &&
    a.generation === b.generation &&
    a.first === b.first &&
    a.total === b.total &&
    a.lines === b.lines &&
    a.lineEnd === b.lineEnd
  );
}

export function useLogView(sessionId: string | null, filter: LogViewFilter) {
  const [status, setStatus] = useState<LogViewStatus | null>(null);
  const [version, setVersion] = useState(0);
  const [failed, setFailed] = useState(false);
  const failedRef = useRef(failed);
  failedRef.current = failed;
  const pages = useRef(new Map<number, Page>());
  const loading = useRef(new Set<number>());
  const generation = useRef<number | null>(null);
  const statusRef = useRef<LogViewStatus | null>(null);
  const requestKey = `${sessionId}|${filter.levels.join(",")}|${filter.search}|${filter.fromLine}`;
  const requestKeyRef = useRef(requestKey);
  requestKeyRef.current = requestKey;
  const filterRef = useRef(filter);
  filterRef.current = filter;

  const accept = useCallback((key: string, next: LogViewStatus) => {
    if (key !== requestKeyRef.current) return false;
    if (generation.current !== null && next.generation < generation.current) return false;
    if (generation.current !== next.generation) {
      generation.current = next.generation;
      pages.current.clear();
      loading.current.clear();
      setVersion((v) => v + 1);
    }
    if (!sameStatus(statusRef.current, next)) {
      statusRef.current = next;
      setStatus(next);
    }
    return true;
  }, []);

  useEffect(() => {
    generation.current = null;
    statusRef.current = null;
    pages.current.clear();
    loading.current.clear();
    setStatus(null);
    setFailed(false);
    setVersion((v) => v + 1);
    if (!sessionId) return;

    const key = requestKey;
    let cancelled = false;
    let polling = false;
    const poll = async () => {
      if (cancelled || polling) return;
      polling = true;
      try {
        if (accept(key, await getLogViewStatus(sessionId, filterRef.current))) setFailed(false);
      } catch (e) {
        if (key === requestKeyRef.current && !failedRef.current) {
          logError(`[useLogView] status for session ${sessionId} failed: ${parseErrorMessage(e)}`);
          setFailed(true);
        }
      } finally {
        polling = false;
      }
    };
    void poll();
    const interval = setInterval(() => void poll(), POLL_INTERVAL_MS);
    return () => {
      cancelled = true;
      clearInterval(interval);
    };
  }, [requestKey, sessionId, accept]);

  const loadPage = useCallback(
    async (page: number) => {
      if (!sessionId || loading.current.has(page)) return;
      const key = requestKeyRef.current;
      loading.current.add(page);
      try {
        const response = await getLogViewRows(sessionId, filterRef.current, page * PAGE_ROWS, PAGE_ROWS);
        if (!accept(key, response.status)) return;
        pages.current.delete(page);
        pages.current.set(page, {
          rows: response.rows,
          end: Math.min((page + 1) * PAGE_ROWS, response.status.total),
        });
        for (const oldest of pages.current.keys()) {
          if (pages.current.size <= MAX_PAGES) break;
          pages.current.delete(oldest);
        }
        setVersion((v) => v + 1);
      } catch (e) {
        logError(`[useLogView] rows for session ${sessionId} failed: ${parseErrorMessage(e)}`);
        setTimeout(() => setVersion((v) => v + 1), POLL_INTERVAL_MS);
      } finally {
        loading.current.delete(page);
      }
    },
    [sessionId, accept],
  );

  const load = useCallback(
    (start: number, end: number) => {
      const current = statusRef.current;
      if (!current) return;
      const from = Math.max(start, current.first);
      const to = Math.min(end, current.total - 1);
      for (let page = Math.floor(from / PAGE_ROWS); page * PAGE_ROWS <= to; page++) {
        const cached = pages.current.get(page);
        const wanted = Math.min((page + 1) * PAGE_ROWS, current.total);
        if (!cached || cached.end < wanted) void loadPage(page);
      }
    },
    [loadPage],
  );

  const row = useCallback((index: number): LogViewRow | undefined => {
    if (index < (statusRef.current?.first ?? 0)) return undefined;
    const page = pages.current.get(Math.floor(index / PAGE_ROWS));
    const candidate = page?.rows[index - (page.rows[0]?.row ?? 0)];
    return candidate?.row === index ? candidate : undefined;
  }, []);

  const text = useCallback(
    (start: number, end: number, maxBytes: number) =>
      sessionId ? getLogViewText(sessionId, filterRef.current, start, end, maxBytes) : Promise.resolve(""),
    [sessionId],
  );

  return { status, pending: sessionId !== null && status === null && !failed, version, load, row, text };
}
