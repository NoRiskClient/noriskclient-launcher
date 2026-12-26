import { test } from "node:test";
import assert from "node:assert/strict";
import { musicAt, newSong, songFrom, songLength, type Song } from "../../src/components/clips/editor/music.ts";
import { timeView } from "../../src/components/clips/editor/shared.ts";
import { packDraft, readDraft } from "../../src/components/clips/editor/draft.ts";

const song: Song = { file: "a.mp3", label: "A", fromSeconds: 30, volume: 50, fadeSeconds: 2 };
const plain = timeView([], 14);
const cut = timeView([{ startSeconds: 4, endSeconds: 9 }], 14);
const near = (actual: number | undefined, expected: number) =>
  assert.ok(actual !== undefined && Math.abs(actual - expected) < 1e-9, `${actual} is not ${expected}`);

test("the song starts with the result, not with the recording", () => {
  const stretch = { from: 2, to: 12 };
  assert.equal(musicAt(song, plain, stretch, null, 1.9), null);
  assert.deepEqual(musicAt(song, plain, stretch, null, 2), { at: 30, gain: 0.5 });
  assert.equal(musicAt(song, plain, stretch, null, 12), null);
});

test("the song plays on through a removed stretch", () => {
  const stretch = { from: 1, to: 14 };
  near(musicAt(song, cut, stretch, null, 3.999)?.at, 32.999);
  near(musicAt(song, cut, stretch, null, 9)?.at, 33);
  near(musicAt(song, cut, stretch, null, 10)?.at, 34);
  assert.equal(songLength(song, cut, stretch, null), 8);
});

test("it fades out at the end of the result, or of the song if that comes first", () => {
  const stretch = { from: 0, to: 14 };
  near(musicAt(song, plain, stretch, null, 13)?.gain, 0.25);
  near(musicAt(song, plain, stretch, 34, 3)?.gain, 0.25);
  assert.equal(musicAt(song, plain, stretch, 34, 4), null);
  assert.equal(musicAt(song, plain, stretch, 20, 1), null);
  near(musicAt({ ...song, fadeSeconds: 0 }, plain, stretch, null, 13.9)?.gain, 0.5);
});

test("another song keeps the settings but starts at its beginning", () => {
  const next = newSong({ file: "b.wav", label: "B" }, song);
  assert.deepEqual(next, { file: "b.wav", label: "B", fromSeconds: 0, volume: 50, fadeSeconds: 2 });
  assert.equal(newSong({ file: "b.wav", label: "B" }, null).fromSeconds, 0);
});

test("a stored song is taken over only in a usable form", () => {
  assert.deepEqual(songFrom([song]), song);
  const fresh = newSong({ file: "b.wav", label: "B" }, null);
  assert.equal(JSON.stringify(songFrom([fresh])), JSON.stringify(fresh), "undo would count as a new change");
  assert.equal(songFrom([]), null);
  assert.equal(songFrom([{ label: "no file" }]), null);
  const odd = songFrom([{ file: "a.mp3", fromSeconds: -3, volume: 900, fadeSeconds: "long" }]);
  assert.deepEqual([odd?.fromSeconds, odd?.volume, odd?.fadeSeconds, odd?.label], [0, 100, 1.5, ""]);
});

test("a draft from before there was music still opens", () => {
  const pristine = { start: 0, end: 14, music: [] as object[] };
  const old = JSON.parse(JSON.stringify(packDraft({ start: 2, end: 9 }, 14)));
  assert.deepEqual(readDraft(old, 14, pristine), { start: 2, end: 9, music: [] });
  const scored = JSON.parse(JSON.stringify(packDraft({ start: 2, end: 9, music: [song] }, 14)));
  assert.deepEqual(readDraft(scored, 14, pristine), { start: 2, end: 9, music: [song] });
  assert.equal(readDraft({ ...old, doc: { ...old.doc, music: "loud" } }, 14, pristine), null);
});
