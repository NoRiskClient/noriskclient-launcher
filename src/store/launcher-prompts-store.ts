import { useEffect } from "react";
import { create } from "zustand";
import { activePrompt, LAUNCHER_PROMPTS, type LauncherPromptId } from "../lib/launcher-prompts";
import { readStored, writeStored } from "../utils/local-storage";

const REMEMBERED_KEY = "nrc.prompts.due";

type DueMap = Partial<Record<LauncherPromptId, boolean>>;

const readRemembered = (): DueMap =>
  readStored(
    REMEMBERED_KEY,
    (raw) => {
      const ids: unknown = JSON.parse(raw ?? "[]");
      if (!Array.isArray(ids)) return {};
      return Object.fromEntries(ids.filter((id): id is LauncherPromptId => id in LAUNCHER_PROMPTS).map((id) => [id, true]));
    },
    {},
  );

const remember = (due: DueMap) => {
  const ids = (Object.keys(due) as LauncherPromptId[]).filter((id) => due[id]);
  writeStored(REMEMBERED_KEY, ids.length > 0 ? JSON.stringify(ids) : null);
};

interface LauncherPromptsState {
  due: DueMap;
  report: (id: LauncherPromptId, due: boolean) => void;
}

export const useLauncherPromptsStore = create<LauncherPromptsState>((set, get) => ({
  due: readRemembered(),
  report: (id, isDue) => {
    if (get().due[id] === isDue) return;
    const due = { ...get().due, [id]: isDue };
    remember(due);
    set({ due });
  },
}));

export function useLauncherPrompt(id: LauncherPromptId, due: boolean | undefined): boolean {
  const report = useLauncherPromptsStore((state) => state.report);
  useEffect(() => {
    if (due !== undefined) report(id, due);
  }, [id, due, report]);
  return useLauncherPromptsStore((state) => activePrompt(state.due, LAUNCHER_PROMPTS) === id);
}
