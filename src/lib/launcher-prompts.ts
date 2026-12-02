export const LAUNCHER_PROMPTS = {
  legal: 100,
  "ads-optin": 10,
} as const;

export type LauncherPromptId = keyof typeof LAUNCHER_PROMPTS;

export function activePrompt<Id extends string>(due: Partial<Record<Id, boolean>>, priorities: Record<Id, number>): Id | null {
  let best: Id | null = null;
  for (const id of Object.keys(priorities) as Id[]) {
    if (due[id] && (best === null || priorities[id] > priorities[best])) best = id;
  }
  return best;
}
