import type { LogLevel } from "../store/useProcessStore";

export interface ParsedLogLine {
  timestamp: string | null;
  thread: string | null;
  level: LogLevel | null;
  message: string;
}

const LOG_LEVELS: readonly LogLevel[] = ["ERROR", "WARN", "INFO", "DEBUG", "TRACE"];

const LINE_PATTERNS = [
  /^\s*\[(\d{2}:\d{2}:\d{2})\]\s+\[([^/]+)\/([^\]]+)\]:\s*(.*)$/,
  /^\s*\[([^\]]+)\]\s+\[([^/]+)\/([^\]]+)\]\s+\[[^\]]+\]:\s*(.*)$/,
  /^\s*\[([^\]]+)\]\s+\[([^/]+)\/([^\]]+)\]:\s*(.*)$/,
];

export function parseLogLine(line: string): ParsedLogLine {
  for (const pattern of LINE_PATTERNS) {
    const match = line.match(pattern);
    if (!match) continue;
    const level = match[3].toUpperCase() as LogLevel;
    return {
      timestamp: match[1].match(/\d{2}:\d{2}:\d{2}/)?.[0] ?? match[1],
      thread: match[2],
      level: LOG_LEVELS.includes(level) ? level : null,
      message: match[4].trim(),
    };
  }
  return { timestamp: null, thread: null, level: null, message: line.trimEnd() };
}
