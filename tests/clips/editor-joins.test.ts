import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  edgeOf,
  findJoins,
  joinCover,
  joinLoudness,
  leadStart,
  longestTransition,
  meetingAt,
  mergedCuts,
  needsBoth,
  partnerTime,
  sideLook,
  spreadTransition,
  voicesAt,
} from "../../src/components/clips/editor/joins.ts";
import { timeView } from "../../src/components/clips/editor/shared.ts";
import type { ClipRemoved, ClipSpeed, ClipTransitionKind } from "../../src/services/clip-service.ts";

const KINDS: ClipTransitionKind[] = ["crossfade", "black", "flash", "slide", "zoom"];
const WHOLE = { left: 0, top: 0, width: 1, height: 1 };

function near(actual: number, expected: number, slack = 1e-6) {
  assert.ok(Math.abs(actual - expected) <= slack, `${actual} is not ${expected}`);
}

function setup(cuts: ClipRemoved[], speeds: ClipSpeed[] = [], start = 0, end = 20) {
  const view = timeView(cuts, 20, speeds);
  return { view, joins: findJoins(cuts, view, speeds, start, end, { from: start, to: end }) };
}

test("a cut without a transition stays hard", () => {
  assert.deepEqual(setup([{ startSeconds: 5, endSeconds: 8 }]).joins, []);
});

test("a transition sits centred on the join and does not change the length", () => {
  const cut = { startSeconds: 5, endSeconds: 8 };
  const plain = timeView([cut], 20, []);
  const { view, joins } = setup([{ ...cut, transition: { kind: "crossfade", seconds: 1 } }]);
  assert.equal(view.length, plain.length);
  assert.equal(joins.length, 1);
  near(joins[0].shown, 5);
  near(joins[0].half, 0.5);
  near(joins[0].opens, 4.5);
  near(joins[0].closes, 8.5);
  near(leadStart(joins[0]), 7.5);
});

test("the other side comes out of the removed piece and meets the edge at the join", () => {
  const { view, joins } = setup([{ startSeconds: 5, endSeconds: 8, transition: { kind: "crossfade", seconds: 1 } }]);
  assert.equal(meetingAt(joins, view, 4.4), null);
  assert.equal(meetingAt(joins, view, 8.6), null);
  const before = meetingAt(joins, view, 4.75);
  assert.ok(before);
  assert.equal(before.side, "before");
  near(before.along, -0.5);
  near(partnerTime(before), 7.75);
  const after = meetingAt(joins, view, 8.25);
  assert.ok(after);
  assert.equal(after.side, "after");
  near(partnerTime(after), 5.25);
  assert.ok(edgeOf(joins[0], "before") < 5);
  assert.equal(edgeOf(joins[0], "after"), 8);
});

test("slow motion next to the cut takes less of the removed piece", () => {
  const speeds = [{ startSeconds: 8, endSeconds: 12, rate: 0.5 }];
  const { joins } = setup([{ startSeconds: 5, endSeconds: 8, transition: { kind: "crossfade", seconds: 1 } }], speeds);
  assert.equal(joins[0].rateAfter, 0.5);
  near(leadStart(joins[0]), 7.75);
});

test("short pieces, short gaps and neighbouring cuts limit the length", () => {
  const cuts = [
    { startSeconds: 5, endSeconds: 8 },
    { startSeconds: 8.6, endSeconds: 9 },
  ];
  const view = timeView(cuts, 20, []);
  const longest = (index: number, kind: ClipTransitionKind) => longestTransition(cuts, index, kind, view, [], 0, 20);
  near(longest(0, "black"), 0.6);
  near(longest(0, "crossfade"), 0.6);
  const small = [{ startSeconds: 5, endSeconds: 5.2 }];
  const smallView = timeView(small, 20, []);
  near(longestTransition(small, 0, "slide", smallView, [], 0, 20), 0.4);
  near(longestTransition(small, 0, "flash", smallView, [], 0, 20), 2);
  const tiny = [{ startSeconds: 5, endSeconds: 5.02 }];
  assert.equal(longestTransition(tiny, 0, "slide", timeView(tiny, 20, []), [], 0, 20), 0);
});

test("two neighbouring transitions never overlap", () => {
  const transition = { kind: "crossfade" as const, seconds: 2 };
  const { joins } = setup([
    { startSeconds: 5, endSeconds: 8, transition },
    { startSeconds: 9, endSeconds: 12, transition },
  ]);
  assert.equal(joins.length, 2);
  assert.ok(joins[0].closes <= joins[1].opens + 1e-9);
});

test("a cut at the edge of the clip has nothing to blend with", () => {
  const { joins } = setup([{ startSeconds: 0, endSeconds: 3, transition: { kind: "black", seconds: 1 } }]);
  assert.deepEqual(joins, []);
});

test("every transition starts on the old picture and ends on the new one", () => {
  const { view, joins } = setup([{ startSeconds: 5, endSeconds: 8, transition: { kind: "crossfade", seconds: 1 } }]);
  const meeting = meetingAt(joins, view, 4.5);
  assert.ok(meeting);
  for (const kind of KINDS.filter(needsBoth)) {
    const opening = { ...meeting, join: { ...meeting.join, kind }, along: -1 };
    const closing = { ...opening, along: 1 };
    const [hidden, shown] = [sideLook(opening, "after", WHOLE), sideLook(closing, "after", WHOLE)];
    if (kind === "slide") {
      near(hidden.shift, 1);
      near(shown.shift, 0);
    } else {
      near(hidden.opacity, 0);
      near(shown.opacity, 1);
    }
    near(sideLook(opening, "before", WHOLE).window?.size ?? 1, 1);
    near(shown.window?.size ?? 1, 1);
  }
});

test("black and flash cover the join completely and leave the ends alone", () => {
  for (const kind of ["black", "flash"] as const) {
    const { view, joins } = setup([{ startSeconds: 5, endSeconds: 8, transition: { kind, seconds: 1 } }]);
    near(joinCover(meetingAt(joins, view, 8))?.opacity ?? 0, 1);
    near(joinCover(meetingAt(joins, view, 4.5))?.opacity ?? 0, 0);
  }
});

test("the crossfaded sound keeps its loudness", () => {
  for (let along = -1; along <= 1; along += 0.1) {
    const [out, into] = [joinLoudness("crossfade", "before", along), joinLoudness("crossfade", "after", along)];
    near(out * out + into * into, 1);
  }
  near(joinLoudness("black", "before", 0), 0);
  assert.equal(joinLoudness("flash", "before", 0), 1);
});

test("the preview sound starts the other side on time from anywhere around the join", () => {
  const cuts: ClipRemoved[] = [{ startSeconds: 5, endSeconds: 8, transition: { kind: "crossfade", seconds: 1 } }];
  const { view, joins } = setup(cuts);
  const early = voicesAt(joins, view, [], view, 3);
  assert.equal(early.length, 2);
  near(early[1].from, 7.5);
  near(early[1].delay(7.5), 1.5);
  near(early[1].delay(8), 2);
  near(early[1].delay(9), 3);
  const inside = voicesAt(joins, view, [], view, 4.75);
  near(inside[1].from, 7.75);
  near(inside[1].delay(7.75), 0);
  near(inside[1].delay(8), 0.25);
  const late = voicesAt(joins, view, [], view, 8.25);
  near(late[1].from, 5.25);
  near(late[1].until ?? 0, 5.5);
  assert.equal(voicesAt(joins, view, [], view, 9).length, 1);
});

test("joining two cuts keeps a transition", () => {
  const transition = { kind: "slide" as const, seconds: 1 };
  const joined = mergedCuts([
    { startSeconds: 2, endSeconds: 4 },
    { startSeconds: 4, endSeconds: 6, transition },
  ]);
  assert.deepEqual(joined, [{ startSeconds: 2, endSeconds: 6, transition }]);
});

test("one transition goes onto every cut that has room for it", () => {
  const flash = { kind: "flash" as const, seconds: 0.5 };
  const slide = { kind: "slide" as const, seconds: 1 };
  const cuts: ClipRemoved[] = [
    { startSeconds: 0, endSeconds: 1 },
    { startSeconds: 4, endSeconds: 6, transition: slide },
    { startSeconds: 9, endSeconds: 9.04, transition: flash },
    { startSeconds: 12, endSeconds: 14 },
  ];
  const { view } = setup(cuts);
  const spread = (transition: ClipRemoved["transition"] | null) =>
    spreadTransition(cuts, transition ?? null, view, [], 0, 20);

  const wide = spread(slide);
  assert.deepEqual(wide.cuts.map(({ transition }) => transition?.kind), [undefined, "slide", "flash", "slide"]);
  assert.deepEqual([wide.changed, wide.skipped], [1, 1]);
  assert.equal(spreadTransition(wide.cuts, slide, view, [], 0, 20).changed, 0);

  const black = spread({ kind: "black", seconds: 1.4 });
  assert.deepEqual(black.cuts.slice(1).map(({ transition }) => transition), Array(3).fill({ kind: "black", seconds: 1.4 }));
  assert.deepEqual([black.changed, black.skipped], [3, 0]);

  const hard = spread(null);
  assert.ok(hard.cuts.every((cut) => !("transition" in cut)));
  assert.deepEqual([hard.changed, hard.skipped], [2, 0]);
  assert.deepEqual(hard.cuts.map(({ startSeconds }) => startSeconds), [0, 4, 9, 12]);
});

test("the button for every cut has a name in every language", () => {
  for (const language of ["de", "en", "es", "fr", "hi", "it", "pl", "pt", "ru", "tr"]) {
    const texts = JSON.parse(readFileSync(new URL(`../../src/i18n/translations/${language}.json`, import.meta.url), "utf8"));
    assert.ok(texts["clips.editor.join.everywhere"] && texts["clips.editor.join.everywhere_short"], language);
  }
});
