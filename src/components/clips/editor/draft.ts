const DRAFT_VERSION = 1;

const LENGTH_SLACK = 0.05;

export interface ClipDraft {
  version: number;
  duration: number;
  doc: unknown;
}

export function packDraft(doc: unknown, duration: number): ClipDraft {
  return { version: DRAFT_VERSION, duration, doc };
}

const ADDED_LATER = ["music", "fades", "zooms", "speeds", "keepTracks", "effects"];

type Fields = Record<string, unknown>;

function isFields(value: unknown): value is Fields {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function fits(value: unknown, example: unknown): boolean {
  if (example === null) return value === null || typeof value === "number";
  if (value === null) return false;
  if (Array.isArray(example)) return Array.isArray(value) && value.every(isFields);
  if (isFields(example)) {
    return isFields(value) && Object.entries(example).every(([key, inner]) => fits(value[key], inner));
  }
  return typeof value === typeof example;
}

function completed(doc: unknown, example: unknown): unknown {
  if (!isFields(doc) || !isFields(example)) return doc;
  const missing = ADDED_LATER.filter((key) => !(key in doc) && key in example);
  return { ...doc, ...Object.fromEntries(missing.map((key) => [key, example[key]])) };
}

export function readDraft<T>(draft: unknown, duration: number, example: T): T | null {
  if (!isFields(draft) || draft.version !== DRAFT_VERSION) return null;
  if (typeof draft.duration !== "number" || Math.abs(draft.duration - duration) > LENGTH_SLACK) return null;
  const doc = completed(draft.doc, example);
  return fits(doc, example) ? (doc as T) : null;
}
