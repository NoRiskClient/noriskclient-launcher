import { test } from "node:test";
import assert from "node:assert/strict";
import type { ClipMarker } from "../../src/services/clip-service.ts";
import { momentsOf, nextMoment, shownMoments } from "../../src/components/clips/editor/markers.ts";
import { timeView } from "../../src/components/clips/editor/shared.ts";

const kill = (atSeconds: number): ClipMarker => ({ kind: "kill", atSeconds });
const times = (moments: { atSeconds: number }[]) => moments.map((moment) => moment.atSeconds);

test("a clip without markers has no moments", () => {
  assert.deepEqual(momentsOf(undefined, 10), []);
  assert.deepEqual(momentsOf([], 10), []);
});

test("broken, unknown and outside markers are left out and the rest is sorted", () => {
  const odd = { kind: "dance", atSeconds: 2 } as unknown as ClipMarker;
  const markers = [kill(8), kill(Number.NaN), kill(-1), kill(10.5), odd, kill(3), kill(0), kill(10)];
  assert.deepEqual(times(momentsOf(markers, 10)), [0, 3, 8, 10]);
});

test("two events in the same second share one moment", () => {
  const moments = momentsOf([kill(3.25), { kind: "death", atSeconds: 3.25, label: "Alex" }, kill(4.25)], 10);
  assert.deepEqual(times(moments), [3.25, 4.25]);
  assert.deepEqual(moments[0].markers.map((marker) => marker.kind), ["kill", "death"]);
});

test("moments in a stretch that was cut out disappear", () => {
  const moments = momentsOf([kill(1), kill(3), kill(5), kill(7)], 10);
  const view = timeView([{ startSeconds: 3, endSeconds: 5 }], 10);
  assert.deepEqual(times(shownMoments(moments, view)), [1, 5, 7]);
  assert.deepEqual(times(shownMoments(moments, timeView([], 10))), [1, 3, 5, 7]);
});

test("next and previous walk through all moments and stop at the ends", () => {
  const moments = momentsOf([kill(1), kill(3), kill(7)], 10);
  const walk = (by: 1 | -1, from: number) => {
    const seen: number[] = [];
    let moment = nextMoment(moments, from, by, 0.05);
    while (moment) {
      seen.push(moment.atSeconds);
      moment = nextMoment(moments, moment.atSeconds, by, 0.05);
    }
    return seen;
  };
  assert.deepEqual(walk(1, 0), [1, 3, 7]);
  assert.deepEqual(walk(-1, 10), [7, 3, 1]);
  assert.equal(nextMoment(moments, 3.4, -1, 1)?.atSeconds, 1);
  assert.equal(nextMoment(moments, 3.4, -1, 0.05)?.atSeconds, 3);
});
