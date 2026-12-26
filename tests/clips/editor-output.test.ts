import { test } from "node:test";
import assert from "node:assert/strict";
import {
  DEFAULT_OUTPUT,
  canCopy,
  keepsTracks,
  madeClip,
  madeGif,
  outputLimits,
  outputWarning,
  tracksBlocked,
} from "../../src/components/clips/editor/output.ts";

const untouched = {
  shape: "original" as const,
  focusX: 0.5,
  focusY: 0.5,
  backdrop: false,
  overlays: [],
  removed: [],
  blanked: [],
  hushed: [],
  videoStart: null,
  song: null,
  zooms: [],
  speeds: [],
  effects: [],
  fades: { fadeIn: 0, fadeOut: 0 },
  keepTracks: false,
  output: DEFAULT_OUTPUT,
};

test("a plain trim is copied without encoding again", () => {
  assert.equal(canCopy(untouched), true);
});

test("everything that changes the picture or the file has to be rendered", () => {
  const span = { startSeconds: 1, endSeconds: 2 };
  for (const change of [
    { shape: "vertical" as const },
    { overlays: [span] },
    { removed: [span] },
    { blanked: [span] },
    { hushed: [span] },
    { videoStart: 1 },
    { song: { file: "a.mp3" } },
    { zooms: [span] },
    { speeds: [span] },
    { effects: [span] },
    { fades: { fadeIn: 0.5, fadeOut: 0 } },
    { fades: { fadeIn: 0, fadeOut: 0.5 } },
    { keepTracks: true },
    { output: { ...DEFAULT_OUTPUT, format: "gif" as const } },
    { output: { ...DEFAULT_OUTPUT, quality: "size" as const } },
    { output: { ...DEFAULT_OUTPUT, quality: "bitrate" as const } },
  ]) {
    assert.equal(canCopy({ ...untouched, ...change }), false, JSON.stringify(change));
  }
});

test("each quality sends only its own limit", () => {
  assert.deepEqual(outputLimits(DEFAULT_OUTPUT), { bitrateKbps: null, maxBytes: null });
  assert.deepEqual(outputLimits({ ...DEFAULT_OUTPUT, quality: "bitrate", mbits: 12 }), { bitrateKbps: 12_000, maxBytes: null });
  assert.deepEqual(outputLimits({ ...DEFAULT_OUTPUT, quality: "size", megabytes: 20 }), { bitrateKbps: null, maxBytes: 20_000_000 });
  assert.deepEqual(outputLimits({ ...DEFAULT_OUTPUT, format: "gif", quality: "size" }), { bitrateKbps: null, maxBytes: null });
});

test("a clip too long for its size limit is announced before saving", () => {
  const discord = { ...DEFAULT_OUTPUT, quality: "size" as const, megabytes: 20 };
  assert.equal(outputWarning(discord, 30), null);
  assert.equal(outputWarning(discord, 120), "poor");
  assert.equal(outputWarning(discord, 300), "too_long");
  assert.equal(outputWarning({ ...DEFAULT_OUTPUT, format: "gif" }, 12), "gif_cut");
  assert.equal(outputWarning({ ...DEFAULT_OUTPUT, format: "gif" }, 9), null);
});

test("a finished file is read the way the engine names its fields", () => {
  const clip = JSON.parse(
    '{"path":"b.mp4","source":"a.mp4","width":1920,"height":1080,"duration_seconds":8.5,"size_bytes":18400000}',
  );
  assert.deepEqual(madeClip(clip), { path: "b.mp4", gif: false, durationSeconds: 8.5, sizeBytes: 18_400_000 });

  const gif = JSON.parse(
    '{"path":"b.gif","source":"a.mp4","width":400,"height":225,"frames":38,"durationSeconds":3,"sizeBytes":850000,"truncated":false}',
  );
  assert.deepEqual(madeGif(gif), { path: "b.gif", gif: true, durationSeconds: 3, sizeBytes: 850_000 });
});

test("sound tracks are only kept apart in a video without a size limit", () => {
  const discord = { ...DEFAULT_OUTPUT, quality: "size" as const };
  const gif = { ...DEFAULT_OUTPUT, format: "gif" as const };
  assert.equal(keepsTracks(true, DEFAULT_OUTPUT, 2), true);
  assert.equal(keepsTracks(true, { ...DEFAULT_OUTPUT, quality: "bitrate" }, 2), true);
  assert.equal(keepsTracks(false, DEFAULT_OUTPUT, 2), false);
  assert.equal(keepsTracks(true, discord, 2), false);
  assert.equal(keepsTracks(true, gif, 2), false);
  assert.equal(keepsTracks(true, DEFAULT_OUTPUT, 0), false);
  assert.equal(tracksBlocked(DEFAULT_OUTPUT, 2), null);
  assert.equal(tracksBlocked(discord, 2), "size");
  assert.equal(tracksBlocked(discord, 0), "none");
});
