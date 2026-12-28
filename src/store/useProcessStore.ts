import { create } from "zustand";
import { invoke } from "@tauri-apps/api/core";
import { ProcessMetadata, ProcessState } from "../types/processState";
import { parseErrorMessage } from "../utils/error-utils";

export type LogLevel = "ERROR" | "WARN" | "INFO" | "DEBUG" | "TRACE" | "UNKNOWN";

export interface LogEntry {
  id: string;
  processId: string;
  timestamp: Date | null; // null for continuation lines
  level: LogLevel;
  thread: string | null;
  message: string;
  raw: string;
}

const MAX_LAUNCHER_LOG_ENTRIES = 500;

export interface ProcessMetrics {
  processId: string;
  memoryBytes: number;
  cpuPercent: number;
  timestamp: Date;
}

interface ProcessStore {
  // State
  processes: ProcessMetadata[];
  stoppedProcesses: Map<string, ProcessMetadata>; // Beendete Prozesse (Frontend-only retention)
  processEndTimes: Map<string, number>; // End time in ms for stopped processes
  launcherLogs: Map<string, LogEntry[]>; // Launcher status logs by profileId
  metrics: Map<string, ProcessMetrics>;
  logClearLines: Map<string, number>;
  selectedProcessId: string | null;
  isLoading: boolean;
  error: string | null;

  // Actions
  fetchProcesses: () => Promise<void>;
  setProcesses: (processes: ProcessMetadata[]) => void;
  selectProcess: (processId: string | null) => void;
  markProcessStopped: (processId: string, metadata: ProcessMetadata) => void;

  clearSessionLog: (sessionId: string, lineEnd: number) => void;

  // Launcher log actions (for launch status messages)
  addLauncherLog: (profileId: string, message: string) => void;
  clearLauncherLogs: (profileId: string) => void;

  // Metrics actions
  updateMetrics: (processId: string, metrics: ProcessMetrics) => void;

  // Process actions
  stopProcess: (processId: string) => Promise<void>;
}

export const NO_LOGS: LogEntry[] = [];

export const useProcessStore = create<ProcessStore>((set, get) => ({
  // Initial state
  processes: [],
  stoppedProcesses: new Map(),
  processEndTimes: new Map(),
  launcherLogs: new Map(),
  metrics: new Map(),
  logClearLines: new Map(),
  selectedProcessId: null,
  isLoading: false,
  error: null,

  // Fetch processes from backend
  fetchProcesses: async () => {
    set({ isLoading: true, error: null });
    try {
      const processes = await invoke<ProcessMetadata[]>("get_processes");

      // Get running profile IDs to clean up stoppedProcesses
      const runningProfileIds = new Set(processes.map(p => p.profile_id));

      // Clean up stopped processes whose profile now has a running process
      const currentState = get();
      const newStoppedProcesses = new Map(currentState.stoppedProcesses);
      const newProcessEndTimes = new Map(currentState.processEndTimes);
      let newSelectedProcessId = currentState.selectedProcessId;

      for (const [id, stoppedProcess] of newStoppedProcesses) {
        if (runningProfileIds.has(stoppedProcess.profile_id)) {
          // If this stopped process was selected, select the new running one instead
          if (currentState.selectedProcessId === id) {
            const newProcess = processes.find(p => p.profile_id === stoppedProcess.profile_id);
            if (newProcess) {
              newSelectedProcessId = newProcess.id;
            }
          }
          newStoppedProcesses.delete(id);
          newProcessEndTimes.delete(id);
        }
      }

      set({
        processes,
        stoppedProcesses: newStoppedProcesses,
        processEndTimes: newProcessEndTimes,
        selectedProcessId: newSelectedProcessId,
        isLoading: false
      });

      // Auto-select first running process if none selected
      const state = get();
      if (!state.selectedProcessId && processes.length > 0) {
        const runningProcess = processes.find(p => p.state === "Running");
        if (runningProcess) {
          set({ selectedProcessId: runningProcess.id });
        } else {
          set({ selectedProcessId: processes[0].id });
        }
      }
    } catch (error) {
      set({ error: parseErrorMessage(error), isLoading: false });
      console.error("Failed to fetch processes:", error);
    }
  },

  setProcesses: (processes) => {
    set({ processes });
  },

  selectProcess: (processId) => {
    set({ selectedProcessId: processId });
  },

  // Mark a process as stopped (frontend-only retention)
  markProcessStopped: (processId, metadata) => {
    set((state) => {
      const newStoppedProcesses = new Map(state.stoppedProcesses);
      newStoppedProcesses.set(processId, metadata);

      // Record the end time for timer display
      const newProcessEndTimes = new Map(state.processEndTimes);
      newProcessEndTimes.set(processId, Date.now());

      // If this process was running, remove it from active processes list
      // (it will be kept in stoppedProcesses instead)
      const newProcesses = state.processes.filter(p => p.id !== processId);

      return {
        stoppedProcesses: newStoppedProcesses,
        processEndTimes: newProcessEndTimes,
        processes: newProcesses,
      };
    });
  },

  clearSessionLog: (sessionId, lineEnd) => {
    set((state) => {
      const logClearLines = new Map(state.logClearLines);
      logClearLines.set(sessionId, lineEnd);
      return { logClearLines };
    });
  },

  // Launcher log actions (for launch status messages by profileId)
  addLauncherLog: (profileId, message) => {
    set((state) => {
      const newLauncherLogs = new Map(state.launcherLogs);
      const profileLogs = newLauncherLogs.get(profileId) || [];

      const entry: LogEntry = {
        id: `launcher-${profileId}-${Date.now()}`,
        processId: profileId, // Use profileId as processId for launcher logs
        timestamp: new Date(),
        level: "INFO",
        thread: "Launcher",
        message: message,
        raw: `[Launcher] ${message}`,
      };

      newLauncherLogs.set(
        profileId,
        [...profileLogs, entry].slice(-MAX_LAUNCHER_LOG_ENTRIES),
      );
      return { launcherLogs: newLauncherLogs };
    });
  },

  clearLauncherLogs: (profileId) => {
    set((state) => {
      const newLauncherLogs = new Map(state.launcherLogs);
      newLauncherLogs.delete(profileId);
      return { launcherLogs: newLauncherLogs };
    });
  },

  // Metrics actions
  updateMetrics: (processId, metrics) => {
    set((state) => {
      const previous = state.metrics.get(processId);
      if (
        previous &&
        previous.memoryBytes === metrics.memoryBytes &&
        previous.cpuPercent === metrics.cpuPercent
      ) {
        return {};
      }
      const newMetrics = new Map(state.metrics);
      newMetrics.set(processId, metrics);
      return { metrics: newMetrics };
    });
  },

  // Process actions
  stopProcess: async (processId) => {
    try {
      await invoke("stop_process", { processId });
    } catch (error) {
      console.error("Failed to stop process:", error);
      set({ error: parseErrorMessage(error) });
    }
  },
}));

// Helper to check if a process is active (running or crashed)
export function isProcessActive(state: ProcessState): boolean {
  return state === "Running" || state === "Starting" ||
         (typeof state === "object" && "Crashed" in state);
}

// Helper to get status string from ProcessState
export function getProcessStatus(state: ProcessState): "running" | "idle" | "crashed" | "starting" | "stopping" {
  if (state === "Running") return "running";
  if (state === "Starting") return "starting";
  if (state === "Stopping") return "stopping";
  if (state === "Stopped") return "idle";
  if (typeof state === "object" && "Crashed" in state) return "crashed";
  return "idle";
}
