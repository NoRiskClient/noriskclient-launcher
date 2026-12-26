import { test } from "node:test";
import assert from "node:assert/strict";
import { packDraft, readDraft } from "../../src/components/clips/editor/draft.ts";

const pristine = {
  overlays: [] as object[],
  start: 0,
  end: 14,
  picture: { start: null as number | null, end: null as number | null },
  volumes: {} as Record<number, number>,
  framing: { shape: "original", focusX: 0.5, backdrop: false },
  separate: false,
  cuts: { removed: [] as object[], muted: {} },
};

const edited = {
  ...pristine,
  start: 2.5,
  overlays: [{ kind: "text" }],
  picture: { start: 1, end: null },
  volumes: { 1: 40 },
  cuts: { removed: [{ startSeconds: 3, endSeconds: 4 }], muted: { 1: [] } },
};

const stored = (draft: unknown) => JSON.parse(JSON.stringify(draft));

test("a draft comes back exactly as it was left", () => {
  assert.deepEqual(readDraft(stored(packDraft(edited, 14)), 14.01, pristine), edited);
});

test("a draft for another length of the clip is not applied", () => {
  assert.equal(readDraft(stored(packDraft(edited, 14)), 9, pristine), null);
});

test("a missing, foreign or damaged draft is ignored instead of breaking the editor", () => {
  const draft = stored(packDraft(edited, 14));
  for (const broken of [
    null,
    "text",
    [],
    {},
    { ...draft, version: 99 },
    { ...draft, duration: "14" },
    { ...draft, doc: null },
    { ...draft, doc: { ...draft.doc, framing: undefined } },
    { ...draft, doc: { ...draft.doc, end: null } },
    { ...draft, doc: { ...draft.doc, overlays: [null] } },
    { ...draft, doc: { ...draft.doc, cuts: { removed: {} } } },
  ]) {
    assert.equal(readDraft(broken, 14, pristine), null, JSON.stringify(broken));
  }
});

test("a draft from before a new kind of edit still opens with that edit untouched", () => {
  const newer = { ...pristine, fades: { fadeIn: 0, fadeOut: 0 } };
  assert.deepEqual(readDraft(stored(packDraft(edited, 14)), 14, newer), { ...edited, fades: { fadeIn: 0, fadeOut: 0 } });
  const damaged = stored(packDraft({ ...edited, fades: { fadeIn: "1" } }, 14));
  assert.equal(readDraft(damaged, 14, newer), null);
});

test("a draft from before separate sound tracks still opens with them off", () => {
  const newer = { ...pristine, keepTracks: false };
  assert.deepEqual(readDraft(stored(packDraft(edited, 14)), 14, newer), { ...edited, keepTracks: false });
  const damaged = stored(packDraft({ ...edited, keepTracks: "yes" }, 14));
  assert.equal(readDraft(damaged, 14, newer), null);
});
