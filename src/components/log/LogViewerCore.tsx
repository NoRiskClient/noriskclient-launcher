import { shareLogWithToast } from "../share/share-toast";
import { useState, useEffect, useRef, useCallback, useMemo } from "react";
import { createPortal } from "react-dom";
import { Icon } from "@iconify/react";
import { toast } from "react-hot-toast";
import { useTranslation } from "react-i18next";
import { useThemeStore } from "../../store/useThemeStore";
import { useLogSettingsStore } from "../../store/useLogSettingsStore";
import { LogEntry, LogLevel, useProcessStore } from "../../store/useProcessStore";
import { useLogView } from "../../hooks/useLogView";
import { useDebounce } from "../../hooks/useDebounce";
import { parseLogLine } from "../../lib/log-line";
import type { LogViewRow } from "../../services/process-service";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { Virtuoso, type VirtuosoHandle } from "react-virtuoso";

const MAX_LOG_TEXT_BYTES = 5 * 1024 * 1024;
const PREFETCH_ROWS = 100;
const LOG_LEVELS: LogLevel[] = ["ERROR", "WARN", "INFO", "DEBUG", "TRACE", "UNKNOWN"];

// Hex colors for filter buttons
const LEVEL_COLORS: Record<LogLevel, string> = {
  ERROR: "#f87171",
  WARN: "#fbbf24",
  INFO: "#60a5fa",
  DEBUG: "#22d3ee",
  TRACE: "#a78bfa",
  UNKNOWN: "#9ca3af",
};

// Get Tailwind color class for log level
function getLevelColorClass(level: LogLevel | undefined): string {
  switch (level) {
    case "ERROR":
      return "text-red-400";
    case "WARN":
      return "text-yellow-400";
    case "INFO":
      return "text-blue-400";
    case "DEBUG":
      return "text-cyan-400";
    case "TRACE":
      return "text-purple-400";
    default:
      return "text-white/70";
  }
}

interface DisplayLogLine {
  timestamp: string | null;
  level: LogLevel;
  thread: string | null;
  message: string;
}

function logEntryToDisplayLine(entry: LogEntry): DisplayLogLine {
  const timestamp = entry.timestamp
    ? entry.timestamp.toLocaleTimeString("de-DE", {
        hour: "2-digit",
        minute: "2-digit",
        second: "2-digit",
      })
    : null;

  return {
    timestamp,
    level: entry.level,
    thread: entry.thread,
    message: entry.message,
  };
}

function logRowToDisplayLine(row: LogViewRow): DisplayLogLine {
  const { timestamp, thread, message } = parseLogLine(row.text);
  return { timestamp, level: row.level, thread, message };
}

function formatLogLineForCopy(log: DisplayLogLine): string {
  if (log.timestamp) return `[${log.timestamp}] [${log.thread || "main"}/${log.level}] ${log.message}`;
  return `    ${log.message}`;
}

function getLogIndexFromNode(node: Node | null): number | null {
  if (!node) return null;
  const element = node.nodeType === Node.ELEMENT_NODE ? (node as Element) : node.parentElement;
  const row = element?.closest("[data-log-index]");
  if (!row) return null;
  const index = Number.parseInt(row.getAttribute("data-log-index") ?? "", 10);
  return Number.isNaN(index) ? null : index;
}

function getLogIndexFromPoint(clientX: number, clientY: number): number | null {
  return getLogIndexFromNode(document.elementFromPoint(clientX, clientY));
}

export interface LogViewerCoreProps {
  sessionId?: string | null;
  launcherLogs: LogEntry[];
  onClear?: () => void;
  showNoLogsMessage?: boolean;
  noLogsIcon?: string;
  noLogsTitle?: string;
  noLogsSubtitle?: string;
  logFiles?: string[];
  selectedLogPath?: string | null;
  onLogSelect?: (path: string) => void;
  onOpenFolder?: () => void;
}

export function LogViewerCore({
  sessionId = null,
  launcherLogs,
  onClear,
  showNoLogsMessage = true,
  noLogsIcon = "solar:document-text-bold",
  noLogsTitle = "NO LOGS YET",
  noLogsSubtitle = "Waiting for log output...",
  logFiles,
  selectedLogPath,
  onLogSelect,
  onOpenFolder,
}: LogViewerCoreProps) {
  const { t } = useTranslation();
  const accentColor = useThemeStore((state) => state.accentColor);
  const showThreadPrefix = useLogSettingsStore((state) => state.showThreadPrefix);
  const toggleShowThreadPrefix = useLogSettingsStore((state) => state.toggleShowThreadPrefix);
  const [searchTerm, setSearchTerm] = useState("");
  const debouncedSearchTerm = useDebounce(searchTerm, 300);
  const [levelFilters, setLevelFilters] = useState<Record<LogLevel, boolean>>({
    ERROR: true,
    WARN: true,
    INFO: true,
    DEBUG: true,
    TRACE: false,
    UNKNOWN: true,
  });
  const [isAutoscrollEnabled, setIsAutoscrollEnabled] = useState(true);
  const [isSettingsOpen, setIsSettingsOpen] = useState(false);
  const settingsButtonRef = useRef<HTMLButtonElement>(null);
  const settingsPopupRef = useRef<HTMLDivElement>(null);
  const fileDropdownButtonRef = useRef<HTMLButtonElement>(null);
  const fileDropdownRef = useRef<HTMLDivElement>(null);
  const [isFileDropdownOpen, setIsFileDropdownOpen] = useState(false);
  const logContainerRef = useRef<HTMLDivElement>(null);
  const virtuosoRef = useRef<VirtuosoHandle>(null);
  const [selectionRange, setSelectionRange] = useState<{ start: number; end: number } | null>(null);
  const [isPointerSelecting, setIsPointerSelecting] = useState(false);
  const selectionAnchorIndexRef = useRef<number | null>(null);
  const isMouseSelectingRef = useRef(false);
  const isAutoscrollEnabledRef = useRef(isAutoscrollEnabled);
  isAutoscrollEnabledRef.current = isAutoscrollEnabled;
  // State for delayed "NO LOGS YET" display
  const [showNoLogs, setShowNoLogs] = useState(false);

  const searchQuery = debouncedSearchTerm.trim().toLowerCase();
  const fromLine = useProcessStore((state) => (sessionId ? state.logClearLines.get(sessionId) ?? 0 : 0));
  const clearSessionLog = useProcessStore((state) => state.clearSessionLog);
  const logFilter = useMemo(
    () => ({ levels: LOG_LEVELS.filter((level) => levelFilters[level]), search: searchQuery, fromLine }),
    [levelFilters, searchQuery, fromLine],
  );
  const sessionLog = useLogView(sessionId, logFilter);
  const sessionStatus = sessionLog.status;
  const showsSession = sessionStatus !== null && sessionStatus.lineEnd > 0;

  const launcherLines = useMemo(
    () =>
      launcherLogs
        .filter(
          (log) =>
            levelFilters[log.level] &&
            (!searchQuery ||
              log.message.toLowerCase().includes(searchQuery) ||
              log.thread?.toLowerCase().includes(searchQuery) ||
              log.level.toLowerCase().includes(searchQuery)),
        )
        .map(logEntryToDisplayLine),
    [launcherLogs, levelFilters, searchQuery],
  );

  const firstRow = showsSession ? sessionStatus.first : 0;
  const totalRows = showsSession ? sessionStatus.total : launcherLines.length;
  const rowCount = totalRows - firstRow;
  const listKey = showsSession ? `session-${sessionStatus.generation}-${firstRow}` : "launcher";
  const topRowRef = useRef<{ row: number; offset: number } | null>(null);
  const rememberTopRow = useCallback(() => {
    const scroller = logContainerRef.current?.querySelector("[data-virtuoso-scroller]");
    if (!scroller) return;
    const top = scroller.getBoundingClientRect().top;
    const rows = scroller.querySelectorAll<HTMLElement>("[data-log-index]");
    for (const row of rows) {
      const box = row.getBoundingClientRect();
      if (box.bottom <= top) continue;
      topRowRef.current = { row: Number(row.dataset.logIndex), offset: top - box.top };
      return;
    }
  }, []);
  const topRow = topRowRef.current;
  const initialLocation =
    isAutoscrollEnabled || !topRow || topRow.row >= totalRows
      ? Math.max(0, rowCount - 1)
      : topRow.row < firstRow
        ? 0
        : { index: topRow.row - firstRow, align: "start" as const, offset: topRow.offset };

  const lineAt = (index: number): DisplayLogLine | undefined => {
    if (!showsSession) return launcherLines[index];
    const row = sessionLog.row(index);
    return row ? logRowToDisplayLine(row) : undefined;
  };

  const readRows = useCallback(
    async (start: number, end: number): Promise<string> => {
      if (showsSession) return sessionLog.text(start, end, MAX_LOG_TEXT_BYTES);
      return launcherLines
        .slice(start, end + 1)
        .map(formatLogLineForCopy)
        .join("\n");
    },
    [showsSession, sessionLog, launcherLines],
  );
  const readRowsRef = useRef(readRows);
  readRowsRef.current = readRows;

  const visibleRangeRef = useRef({ start: 0, end: 0 });
  const { load: loadSessionRows } = sessionLog;
  const loadAround = useCallback(
    (start: number, end: number) => {
      visibleRangeRef.current = { start, end };
      loadSessionRows(start - PREFETCH_ROWS, end + PREFETCH_ROWS);
    },
    [loadSessionRows],
  );
  useEffect(() => {
    const { start, end } = visibleRangeRef.current;
    loadSessionRows(start - PREFETCH_ROWS, end + PREFETCH_ROWS);
  }, [sessionStatus, sessionLog.version, loadSessionRows]);

  useEffect(() => {
    if (sessionId && sessionStatus && fromLine > sessionStatus.lineEnd) clearSessionLog(sessionId, 0);
  }, [sessionId, sessionStatus, fromLine, clearSessionLog]);

  const selectionRangeRef = useRef(selectionRange);
  selectionRangeRef.current = selectionRange;

  useEffect(() => {
    if (isMouseSelectingRef.current) return;
    if (!isAutoscrollEnabled || rowCount === 0) return;
    const jumpToBottom = () =>
      virtuosoRef.current?.scrollToIndex({
        index: rowCount - 1,
        align: "end",
        behavior: "auto",
      });
    jumpToBottom();
    const raf = requestAnimationFrame(jumpToBottom);
    return () => cancelAnimationFrame(raf);
  }, [rowCount, totalRows, sessionLog.version, listKey, isAutoscrollEnabled]);

  const userScrollRef = useRef(false);
  const userScrollTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const scrollingUpRef = useRef(false);
  const markUserScroll = useCallback(() => {
    scrollingUpRef.current = false;
    userScrollRef.current = true;
    if (userScrollTimer.current) clearTimeout(userScrollTimer.current);
    userScrollTimer.current = setTimeout(() => {
      userScrollRef.current = false;
    }, 400);
  }, []);
  useEffect(() => () => {
    if (userScrollTimer.current) clearTimeout(userScrollTimer.current);
  }, []);

  const handleWheel = (event: React.WheelEvent<HTMLDivElement>) => {
    markUserScroll();
    const scroller = event.currentTarget.querySelector("[data-virtuoso-scroller]");
    if (!scroller) return;
    if (event.deltaY < 0 && scroller.scrollTop > 0) {
      scrollingUpRef.current = true;
      setIsAutoscrollEnabled(false);
    }
    const distanceToBottom = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight;
    if (event.deltaY > 0 && distanceToBottom < 1) setIsAutoscrollEnabled(true);
  };

  const handleAtBottomChange = useCallback((atBottom: boolean) => {
    if (isMouseSelectingRef.current) return;
    if (atBottom) {
      if (!scrollingUpRef.current) setIsAutoscrollEnabled(true);
      return;
    }
    if (userScrollRef.current) setIsAutoscrollEnabled(false);
  }, []);

  // Delay showing "NO LOGS YET" by 1 second to avoid flicker
  useEffect(() => {
    setShowNoLogs(false);
    if (rowCount === 0) {
      const timer = setTimeout(() => setShowNoLogs(true), 1000);
      return () => clearTimeout(timer);
    }
  }, [rowCount]);

  useEffect(() => {
    const handleClickOutside = (event: MouseEvent) => {
      if (
        isSettingsOpen &&
        settingsPopupRef.current &&
        settingsButtonRef.current &&
        !settingsPopupRef.current.contains(event.target as Node) &&
        !settingsButtonRef.current.contains(event.target as Node)
      ) {
        setIsSettingsOpen(false);
      }
      if (
        isFileDropdownOpen &&
        fileDropdownRef.current &&
        fileDropdownButtonRef.current &&
        !fileDropdownRef.current.contains(event.target as Node) &&
        !fileDropdownButtonRef.current.contains(event.target as Node)
      ) {
        setIsFileDropdownOpen(false);
      }
    };

    document.addEventListener("mousedown", handleClickOutside);
    return () => document.removeEventListener("mousedown", handleClickOutside);
  }, [isSettingsOpen, isFileDropdownOpen]);

  const commitSelectionIndices = useCallback((anchorIndex: number, focusIndex: number) => {
    setSelectionRange({
      start: Math.min(anchorIndex, focusIndex),
      end: Math.max(anchorIndex, focusIndex),
    });
  }, []);

  const copySelectedLogs = useCallback(() => {
    const range = selectionRangeRef.current;
    if (!range) return false;

    void readRowsRef.current(range.start, range.end)
      .then((text) => (text ? writeText(text) : undefined))
      .catch((error) => {
        console.error("Failed to copy selected logs:", error);
        toast.error(t("logs.copy_failed", { defaultValue: "Failed to copy logs" }));
      });
    return true;
  }, [t]);

  useEffect(() => {
    selectionAnchorIndexRef.current = null;
    setSelectionRange(null);
    const selection = window.getSelection();
    if (selection?.anchorNode && logContainerRef.current?.contains(selection.anchorNode)) {
      selection.removeAllRanges();
    }
  }, [searchTerm, levelFilters, selectedLogPath, listKey]);

  useEffect(() => {
    const container = logContainerRef.current;
    if (!container) return;

    const lastPointer = { x: 0, y: 0 };
    let edgeScrollRaf: number | null = null;

    const getScroller = () =>
      container.querySelector("[data-virtuoso-scroller]") as HTMLElement | null;

    const getEdgeScrollDelta = (clientY: number) => {
      const rect = container.getBoundingClientRect();
      const edgeThreshold = 56;
      const maxSpeed = 9;

      if (clientY >= rect.bottom - edgeThreshold) {
        const intensity = Math.min(1, (clientY - (rect.bottom - edgeThreshold)) / edgeThreshold);
        return maxSpeed * (0.2 + intensity * 0.8);
      }
      if (clientY <= rect.top + edgeThreshold) {
        const intensity = Math.min(1, (rect.top + edgeThreshold - clientY) / edgeThreshold);
        return -maxSpeed * (0.2 + intensity * 0.8);
      }
      return 0;
    };

    const getVisibleBoundaryIndex = (direction: "up" | "down"): number | null => {
      const rows = Array.from(container.querySelectorAll<HTMLElement>("[data-log-index]"));
      if (rows.length === 0) return null;

      const boundaryRow = direction === "up" ? rows[0] : rows[rows.length - 1];
      const index = Number.parseInt(boundaryRow.getAttribute("data-log-index") ?? "", 10);
      return Number.isNaN(index) ? null : index;
    };

    const updateSelectionFromPointer = (
      clientX: number,
      clientY: number,
      fallbackDirection?: "up" | "down",
    ) => {
      const anchorIndex = selectionAnchorIndexRef.current;
      if (anchorIndex === null) return;

      let hitIndex = getLogIndexFromPoint(clientX, clientY);
      if (hitIndex === null && fallbackDirection) {
        hitIndex = getVisibleBoundaryIndex(fallbackDirection);
      }

      if (hitIndex !== null) {
        commitSelectionIndices(anchorIndex, hitIndex);
      }
    };

    const stopEdgeScroll = () => {
      if (edgeScrollRaf !== null) {
        cancelAnimationFrame(edgeScrollRaf);
        edgeScrollRaf = null;
      }
    };

    const tickEdgeScroll = () => {
      if (!isMouseSelectingRef.current) {
        stopEdgeScroll();
        return;
      }

      const scrollDelta = getEdgeScrollDelta(lastPointer.y);
      if (scrollDelta !== 0) {
        const scroller = getScroller();
        if (scroller) {
          scroller.scrollTop += scrollDelta;
        }
        updateSelectionFromPointer(
          lastPointer.x,
          lastPointer.y,
          scrollDelta < 0 ? "up" : "down",
        );
      }

      if (getEdgeScrollDelta(lastPointer.y) !== 0) {
        edgeScrollRaf = requestAnimationFrame(tickEdgeScroll);
      } else {
        edgeScrollRaf = null;
      }
    };

    const syncEdgeScroll = (clientY: number) => {
      if (getEdgeScrollDelta(clientY) === 0) {
        stopEdgeScroll();
        return;
      }
      if (edgeScrollRaf === null) {
        edgeScrollRaf = requestAnimationFrame(tickEdgeScroll);
      }
    };

    const onPointerDown = (event: PointerEvent) => {
      if (event.button !== 0) return;

      const anchorIndex = getLogIndexFromNode(event.target as Node);
      if (anchorIndex === null) return;

      event.preventDefault();
      window.getSelection()?.removeAllRanges();
      container.focus({ preventScroll: true });

      isMouseSelectingRef.current = true;
      setIsPointerSelecting(true);
      selectionAnchorIndexRef.current = anchorIndex;
      commitSelectionIndices(anchorIndex, anchorIndex);

      container.setPointerCapture(event.pointerId);

      if (isAutoscrollEnabledRef.current) {
        setIsAutoscrollEnabled(false);
      }
    };

    const onPointerMove = (event: PointerEvent) => {
      if (!isMouseSelectingRef.current) return;
      lastPointer.x = event.clientX;
      lastPointer.y = event.clientY;
      updateSelectionFromPointer(event.clientX, event.clientY);
      syncEdgeScroll(event.clientY);
    };

    const onPointerUp = (event: PointerEvent) => {
      if (!isMouseSelectingRef.current) return;

      stopEdgeScroll();
      lastPointer.x = event.clientX;
      lastPointer.y = event.clientY;
      updateSelectionFromPointer(event.clientX, event.clientY);
      isMouseSelectingRef.current = false;
      setIsPointerSelecting(false);

      if (container.hasPointerCapture(event.pointerId)) {
        container.releasePointerCapture(event.pointerId);
      }
    };

    const onKeyDown = (event: KeyboardEvent) => {
      const mod = event.ctrlKey || event.metaKey;
      const key = event.key.toLowerCase();

      if (key === "escape") {
        selectionAnchorIndexRef.current = null;
        setSelectionRange(null);
        window.getSelection()?.removeAllRanges();
        return;
      }

      if (mod && key === "c") {
        if (!selectionRangeRef.current) return;
        event.preventDefault();
        copySelectedLogs();
      }
    };

    container.addEventListener("pointerdown", onPointerDown);
    container.addEventListener("pointermove", onPointerMove);
    container.addEventListener("pointerup", onPointerUp);
    container.addEventListener("pointercancel", onPointerUp);
    container.addEventListener("keydown", onKeyDown);

    return () => {
      stopEdgeScroll();
      container.removeEventListener("pointerdown", onPointerDown);
      container.removeEventListener("pointermove", onPointerMove);
      container.removeEventListener("pointerup", onPointerUp);
      container.removeEventListener("pointercancel", onPointerUp);
      container.removeEventListener("keydown", onKeyDown);
    };
  }, [commitSelectionIndices, copySelectedLogs]);

  const toggleLevelFilter = (level: LogLevel) => {
    setLevelFilters((prev) => ({ ...prev, [level]: !prev[level] }));
  };

  const [isUploading, setIsUploading] = useState(false);

  const handleUpload = async () => {
    if (rowCount === 0) {
      toast.error(t('logs.no_logs_to_upload'));
      return;
    }

    setIsUploading(true);
    try {
      const logText = await readRows(firstRow, totalRows - 1);
      const name = selectedLogPath?.split(/[\\/]/).pop() || "latest.log";
      await shareLogWithToast(logText, name);
    } finally {
      setIsUploading(false);
    }
  };

  const handleClear = () => {
    if (sessionId && sessionStatus) clearSessionLog(sessionId, sessionStatus.lineEnd);
    onClear?.();
  };

  const scrollToBottom = () => {
    setIsAutoscrollEnabled(true);
  };

  const renderLogLine = (index: number) => {
    const log = lineAt(index);
    const isSelected =
      selectionRange !== null && index >= selectionRange.start && index <= selectionRange.end;
    const isLast = index === totalRows - 1;

    if (!log) {
      return <div data-log-index={index} className="py-0.5">{"\u00a0"}</div>;
    }

    return (
      <div
        data-log-index={index}
        className={`flex flex-nowrap items-start py-0.5 px-2 -mx-2 rounded ${isLast ? "pb-2" : ""} ${
          isSelected ? "" : "hover:bg-white/5"
        }`}
        style={isSelected ? { backgroundColor: `${accentColor.value}33` } : undefined}
      >
        {log.timestamp ? (
          <>
            <span className={`pr-2 select-none ${getLevelColorClass(log.level)}`}>
              <span className="opacity-80">[{log.timestamp}]</span>
              {showThreadPrefix && (
                <span className="opacity-80 ml-1">
                  [{log.thread}/{log.level}]
                </span>
              )}
            </span>
            <span
              className={`flex-1 min-w-0 break-words whitespace-pre-wrap ${
                log.level === "ERROR" || log.level === "WARN"
                  ? getLevelColorClass(log.level)
                  : "text-white/90"
              }`}
            >
              {log.message}
            </span>
          </>
        ) : (
          <span
            className={`flex-1 min-w-0 break-words whitespace-pre-wrap ${
              log.level === "ERROR" || log.level === "WARN"
                ? getLevelColorClass(log.level)
                : "text-white/90"
            }`}
          >
            {log.message}
          </span>
        )}
      </div>
    );
  };

  return (
    <div className="flex-1 flex flex-col min-h-0 gap-2">
      {/* Log Header with Search & Filters */}
      <div
        className="px-4 py-3 flex items-center gap-4 rounded-lg bg-black/60 backdrop-blur-sm"
        style={{ boxShadow: `0 4px 20px ${accentColor.value}15` }}
      >
        {/* Search Input */}
        <div
          className="flex items-center gap-2 px-3 py-1.5 rounded flex-1 min-w-[200px] max-w-[300px]"
          style={{
            backgroundColor: `${accentColor.value}15`,
            border: `1px solid ${accentColor.value}30`,
          }}
        >
          <Icon icon="solar:magnifer-bold" className="w-4 h-4 text-white/50" />
          <input
            type="text"
            placeholder={t('placeholders.search_logs')}
            value={searchTerm}
            onChange={(e) => setSearchTerm(e.target.value)}
            className="bg-transparent text-sm font-minecraft text-white/90 placeholder:text-white/40 outline-none flex-1 min-w-0"
          />
          {searchTerm && (
            <button
              onClick={() => setSearchTerm("")}
              className="text-white/40 hover:text-white/70 flex-shrink-0"
            >
              <Icon icon="solar:close-circle-bold" className="w-4 h-4" />
            </button>
          )}
        </div>

        {/* Level Filter Buttons */}
        <div className="flex items-center gap-1.5">
          {(["ERROR", "WARN", "INFO", "DEBUG", "TRACE"] as LogLevel[]).map((level) => (
            <button
              key={level}
              onClick={() => toggleLevelFilter(level)}
              className="px-2.5 py-1 text-xs font-minecraft rounded transition-all"
              style={{
                backgroundColor: levelFilters[level]
                  ? `${LEVEL_COLORS[level]}25`
                  : "rgba(255,255,255,0.05)",
                color: levelFilters[level] ? LEVEL_COLORS[level] : "rgba(255,255,255,0.3)",
                border: `1px solid ${levelFilters[level] ? `${LEVEL_COLORS[level]}50` : "transparent"}`,
              }}
            >
              {level}
            </button>
          ))}
        </div>

        {/* Spacer */}
        <div className="flex-1" />

        {logFiles && logFiles.length > 0 && onLogSelect && (
          <button
            ref={fileDropdownButtonRef}
            onClick={() => setIsFileDropdownOpen(!isFileDropdownOpen)}
            className="flex items-center gap-2 px-3 py-1.5 rounded text-sm font-minecraft transition-all max-w-[250px]"
            style={{
              backgroundColor: isFileDropdownOpen ? `${accentColor.value}25` : `${accentColor.value}15`,
              border: `1px solid ${accentColor.value}30`,
              color: "rgba(255,255,255,0.8)",
            }}
          >
            <Icon icon="solar:document-text-bold" className="w-4 h-4 flex-shrink-0" />
            <span className="truncate">
              {selectedLogPath ? (selectedLogPath.split(/[\\/]/).pop() || selectedLogPath) : t('logs.select_log_placeholder')}
            </span>
            <Icon icon="solar:alt-arrow-down-bold" className="w-3 h-3 flex-shrink-0" />
          </button>
        )}

        {/* Settings Button */}
        <div className="relative">
          <button
            ref={settingsButtonRef}
            onClick={() => setIsSettingsOpen(!isSettingsOpen)}
            className="p-1.5 rounded transition-all hover:bg-white/10"
            style={{
              backgroundColor: isSettingsOpen ? `${accentColor.value}20` : undefined,
              color: isSettingsOpen ? accentColor.value : "rgba(255,255,255,0.5)",
            }}
          >
            <Icon icon="solar:settings-bold" className="w-4 h-4" />
          </button>
        </div>
      </div>

      {/* Log Content */}
      <div
        ref={logContainerRef}
        tabIndex={0}
        role="region"
        aria-label={t("logs.viewer_region")}
        onMouseDown={() => logContainerRef.current?.focus({ preventScroll: true })}
        onWheel={handleWheel}
        onScrollCapture={rememberTopRow}
        onTouchMove={markUserScroll}
        onPointerDown={markUserScroll}
        className="flex-1 min-h-0 flex flex-col p-4 font-mono text-sm rounded-lg bg-black/60 backdrop-blur-sm outline-none focus-visible:ring-1 focus-visible:ring-white/20"
        style={{ boxShadow: `0 4px 20px ${accentColor.value}15` }}
      >
        {rowCount === 0 && sessionLog.pending ? (
          <div className="flex items-center justify-center h-full text-white/30 gap-2">
            <Icon icon="svg-spinners:pulse-3" className="w-5 h-5" />
            <p className="font-minecraft">{t('logs.loading')}</p>
          </div>
        ) : rowCount === 0 ? (
          showNoLogs && showNoLogsMessage && (
            <div className="flex items-center justify-center h-full text-white/30">
              <div className="text-center">
                <Icon icon={noLogsIcon} className="w-12 h-12 mx-auto mb-2" />
                <p className="font-minecraft">{noLogsTitle}</p>
                <p className="text-xs mt-1">{noLogsSubtitle}</p>
              </div>
            </div>
          )
        ) : (
          <Virtuoso
            ref={virtuosoRef}
            className={`custom-scrollbar overflow-x-hidden ${isPointerSelecting ? "select-none" : "select-text"}`}
            style={{ flex: 1, minHeight: 0 }}
            key={listKey}
            totalCount={rowCount}
            computeItemKey={(index) => firstRow + index}
            rangeChanged={({ startIndex, endIndex }) => loadAround(firstRow + startIndex, firstRow + endIndex)}
            increaseViewportBy={{ top: 400, bottom: 400 }}
            atBottomStateChange={handleAtBottomChange}
            initialTopMostItemIndex={initialLocation}
            itemContent={(index) => renderLogLine(firstRow + index)}
          />
        )}
      </div>

      {/* Status Bar */}
      <div
        className="px-4 py-2 flex items-center justify-between rounded-lg bg-black/60 backdrop-blur-sm"
        style={{ boxShadow: `0 4px 20px ${accentColor.value}15` }}
      >
        <div className="flex items-center gap-4 text-white/50 font-minecraft text-xs">
          <span className="flex items-center gap-1.5">
            <Icon icon="solar:document-text-bold" className="w-4 h-4" />
            {sessionLog.pending ? t('logs.loading') : t('logs.lines', { count: rowCount })}
          </span>
          <button
            onClick={() =>
              isAutoscrollEnabled ? setIsAutoscrollEnabled(false) : scrollToBottom()
            }
            className="flex items-center gap-1.5 hover:text-white/70 transition-colors"
            style={{ color: isAutoscrollEnabled ? accentColor.value : undefined }}
          >
            <Icon
              icon={isAutoscrollEnabled ? "solar:arrow-down-bold" : "solar:pause-bold"}
              className="w-4 h-4"
            />
            {isAutoscrollEnabled ? t('logs.following') : t('logs.paused')}
          </button>
          {!isAutoscrollEnabled && (
            <button
              onClick={scrollToBottom}
              className="flex items-center gap-1.5 hover:text-white/70 transition-colors px-2 py-0.5 rounded"
              style={{
                backgroundColor: `${accentColor.value}20`,
                color: accentColor.value
              }}
            >
              <Icon icon="solar:arrow-down-bold" className="w-4 h-4" />
              {t('logs.scroll_to_bottom')}
            </button>
          )}
        </div>

        <div className="flex items-center gap-2">
          {(onClear || sessionId) && (
            <button
              onClick={handleClear}
              className="flex items-center gap-1.5 px-2.5 py-1 rounded hover:bg-white/10 transition-colors text-white/60 hover:text-white/90 font-minecraft text-xs"
            >
              <Icon icon="solar:trash-bin-trash-bold" className="w-4 h-4" />
              {t('logs.clear')}
            </button>
          )}
          {onOpenFolder && (
            <button
              onClick={onOpenFolder}
              className="flex items-center gap-1.5 px-2.5 py-1 rounded hover:bg-white/10 transition-colors text-white/60 hover:text-white/90 font-minecraft text-xs"
            >
              <Icon icon="solar:folder-open-bold" className="w-4 h-4" />
              OPEN FOLDER
            </button>
          )}
          <button
            onClick={handleUpload}
            disabled={isUploading}
            className={`flex items-center gap-1.5 px-2.5 py-1 rounded transition-colors font-minecraft text-xs ${
              isUploading
                ? "bg-white/5 text-white/40 cursor-wait"
                : "hover:bg-white/10 text-white/60 hover:text-white/90"
            }`}
          >
            {isUploading ? (
              <Icon icon="svg-spinners:pulse-3" className="w-4 h-4" />
            ) : (
              <Icon icon="solar:upload-bold" className="w-4 h-4" />
            )}
            {isUploading ? t('logs.uploading') : t('logs.upload')}
          </button>
        </div>
      </div>

      {/* Settings Popup */}
      {isSettingsOpen && settingsButtonRef.current && createPortal(
        <div
          ref={settingsPopupRef}
          className="fixed min-w-[240px] p-3 rounded-lg border"
          style={{
            top: settingsButtonRef.current.getBoundingClientRect().bottom + 8,
            right: window.innerWidth - settingsButtonRef.current.getBoundingClientRect().right,
            backgroundColor: "rgba(0, 0, 0, 0.95)",
            borderColor: `${accentColor.value}40`,
            boxShadow: `0 8px 32px rgba(0, 0, 0, 0.6), 0 0 0 1px ${accentColor.value}20`,
            zIndex: 9999,
          }}
        >
          <div className="text-xs font-minecraft text-white/70 mb-3 pb-2 border-b border-white/10">
            {t('logs.settings')}
          </div>

          <label className="flex items-center gap-3 cursor-pointer group">
            <div
              className="relative w-9 h-5 rounded-full transition-all cursor-pointer"
              style={{
                backgroundColor: showThreadPrefix
                  ? `${accentColor.value}80`
                  : "rgba(255,255,255,0.15)",
              }}
              onClick={toggleShowThreadPrefix}
            >
              <div
                className="absolute top-0.5 w-4 h-4 rounded-full bg-white shadow-md transition-all"
                style={{
                  left: showThreadPrefix ? "calc(100% - 18px)" : "2px",
                }}
              />
            </div>
            <div className="flex-1">
              <div className="text-sm text-white/90 font-minecraft">
                {t('logs.thread_prefix')}
              </div>
              <div className="text-xs text-white/50 font-sans">
                {t('logs.thread_prefix_desc')}
              </div>
            </div>
          </label>
        </div>,
        document.body
      )}

      {isFileDropdownOpen && fileDropdownButtonRef.current && createPortal(
        <div
          ref={fileDropdownRef}
          className="fixed min-w-[200px] max-w-[400px] max-h-[300px] overflow-y-auto p-1 rounded-lg border custom-scrollbar"
          style={{
            top: fileDropdownButtonRef.current.getBoundingClientRect().bottom + 8,
            right: window.innerWidth - fileDropdownButtonRef.current.getBoundingClientRect().right,
            backgroundColor: "rgba(0, 0, 0, 0.95)",
            borderColor: `${accentColor.value}40`,
            boxShadow: `0 8px 32px rgba(0, 0, 0, 0.6), 0 0 0 1px ${accentColor.value}20`,
            zIndex: 9999,
          }}
        >
          {logFiles?.map((path) => {
            const name = path.split(/[\\/]/).pop() || path;
            const isSelected = path === selectedLogPath;
            return (
              <button
                key={path}
                onClick={() => { onLogSelect?.(path); setIsFileDropdownOpen(false); }}
                className="w-full text-left px-3 py-2 text-xs font-minecraft rounded transition-all hover:bg-white/5"
                style={{
                  backgroundColor: isSelected ? `${accentColor.value}20` : undefined,
                  color: isSelected ? accentColor.value : "rgba(255,255,255,0.7)",
                }}
              >
                {name}
              </button>
            );
          })}
        </div>,
        document.body
      )}
    </div>
  );
}
