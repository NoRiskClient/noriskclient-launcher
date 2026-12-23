import type { GameOption } from "../types/gameOptions";

const READ_ONLY_KEYS = new Set(["version"]);

export const isReadOnlyOption = (key: string): boolean => READ_ONLY_KEYS.has(key);

export function filterOptions(
  options: GameOption[],
  label: (key: string) => string,
  ...queries: string[]
): GameOption[] {
  const terms = queries.join(" ").toLowerCase().split(/\s+/).filter(Boolean);
  if (terms.length === 0) return options;
  return options.filter(({ key, value }) => {
    const text = `${label(key)} ${key} ${value}`.toLowerCase();
    return terms.every((term) => text.includes(term));
  });
}

export function applyEdits(options: GameOption[], edits: GameOption[]): GameOption[] {
  const values = new Map(edits.map(({ key, value }) => [key, value]));
  return options.map((option) => {
    const value = values.get(option.key);
    return value === undefined || value === option.value ? option : { ...option, value };
  });
}

export interface OptionsSaver {
  queue: (edit: GameOption) => void;
  flush: () => Promise<void>;
  pending: () => GameOption[];
}

export function createOptionsSaver(
  save: (edits: GameOption[]) => Promise<void>,
  onError: (error: unknown) => void,
  delayMs: number,
): OptionsSaver {
  let queued = new Map<string, string>();
  let timer: ReturnType<typeof setTimeout> | undefined;
  let lastSave: Promise<void> = Promise.resolve();

  const pending = () => Array.from(queued, ([key, value]) => ({ key, value }));

  const flush = () => {
    clearTimeout(timer);
    if (queued.size > 0) {
      const edits = pending();
      queued = new Map();
      lastSave = lastSave.then(() => save(edits)).catch((error) => {
        onError(error);
      });
    }
    return lastSave;
  };

  const queue = ({ key, value }: GameOption) => {
    queued.set(key, value);
    clearTimeout(timer);
    timer = setTimeout(flush, delayMs);
  };

  return { queue, flush, pending };
}

export function shortenNames(names: string[], limit = 3): { names: string; more: number } {
  const shown = names.length <= limit + 1 ? names : names.slice(0, limit);
  return { names: shown.join(", "), more: names.length - shown.length };
}
