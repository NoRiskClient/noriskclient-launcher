import { test } from "node:test";
import assert from "node:assert/strict";
import { applyEdits, createOptionsSaver, filterOptions, isReadOnlyOption, shortenNames } from "../../src/utils/game-options.ts";

const DELAY = 500;
const OPTIONS = [
  { key: "version", value: "4790" },
  { key: "renderDistance", value: "16" },
  { key: "graphicsPreset", value: '"fancy"' },
  { key: "key_key.attack", value: "key.mouse.left" },
];

const option = (key: string, value: string) => ({ key, value });
const sameName = (key: string) => key;
const keys = (options: { key: string }[]) => options.map(({ key }) => key);

function deferred() {
  let resolve!: () => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<void>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function recordingSaver() {
  const saves: { key: string; value: string }[][] = [];
  const errors: unknown[] = [];
  const saver = createOptionsSaver(
    async (edits) => void saves.push(edits),
    (error) => errors.push(error),
    DELAY,
  );
  return { saver, saves, errors };
}

test("an empty search keeps every option", () => {
  assert.deepEqual(filterOptions(OPTIONS, sameName, "", "  "), OPTIONS);
});

test("the search looks at names and values and ignores case", () => {
  assert.deepEqual(keys(filterOptions(OPTIONS, sameName, "RENDER")), ["renderDistance"]);
  assert.deepEqual(keys(filterOptions(OPTIONS, sameName, "fancy")), ["graphicsPreset"]);
});

test("the search finds options by their readable name", () => {
  const label = (key: string) => (key === "renderDistance" ? "Sichtweite" : key);
  assert.deepEqual(keys(filterOptions(OPTIONS, label, "sichtweite")), ["renderDistance"]);
});

test("every search word has to match", () => {
  assert.deepEqual(keys(filterOptions(OPTIONS, sameName, "attack mouse")), ["key_key.attack"]);
  assert.deepEqual(filterOptions(OPTIONS, sameName, "attack fancy"), []);
});

test("the settings search and the tab search are combined", () => {
  assert.deepEqual(keys(filterOptions(OPTIONS, sameName, "key", "left")), ["key_key.attack"]);
  assert.deepEqual(filterOptions(OPTIONS, sameName, "render", "attack"), []);
});

test("only the version is read only", () => {
  assert.deepEqual(keys(OPTIONS.filter(({ key }) => isReadOnlyOption(key))), ["version"]);
});

test("an edit replaces one value and leaves the other options untouched", () => {
  const edited = applyEdits(OPTIONS, [option("renderDistance", "8")]);
  assert.deepEqual(edited[1], option("renderDistance", "8"));
  assert.equal(edited[2], OPTIONS[2]);
  assert.equal(OPTIONS[1].value, "16");
});

test("a value can be cleared", () => {
  assert.equal(applyEdits(OPTIONS, [option("renderDistance", "")])[1].value, "");
});

test("an edit of an unknown option adds nothing", () => {
  assert.deepEqual(applyEdits(OPTIONS, [option("nope", "1")]), OPTIONS);
});

test("quick edits become one save with the last value of each option", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const { saver, saves } = recordingSaver();

  saver.queue(option("fov", "0.1"));
  t.mock.timers.tick(DELAY - 1);
  saver.queue(option("gamma", "1.0"));
  t.mock.timers.tick(DELAY - 1);
  saver.queue(option("fov", "0.2"));
  t.mock.timers.tick(DELAY - 1);
  assert.deepEqual(saves, []);

  t.mock.timers.tick(1);
  await saver.flush();
  assert.deepEqual(saves, [[option("fov", "0.2"), option("gamma", "1.0")]]);
});

test("a flush saves right away and only once", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const { saver, saves } = recordingSaver();

  saver.queue(option("fov", "0.1"));
  await saver.flush();
  t.mock.timers.tick(DELAY);
  await saver.flush();

  assert.deepEqual(saves, [[option("fov", "0.1")]]);
});

test("a flush without edits saves nothing", async () => {
  const { saver, saves } = recordingSaver();
  await saver.flush();
  assert.deepEqual(saves, []);
});

test("edits made during a save wait for it and are saved afterwards", async () => {
  const first = deferred();
  const started: string[] = [];
  const saver = createOptionsSaver(
    (edits) => {
      started.push(edits[0].value);
      return started.length === 1 ? first.promise : Promise.resolve();
    },
    assert.fail,
    DELAY,
  );

  saver.queue(option("fov", "0.1"));
  void saver.flush();
  saver.queue(option("fov", "0.2"));
  const done = saver.flush();
  await new Promise(setImmediate);
  assert.deepEqual(started, ["0.1"]);

  first.resolve();
  await done;
  assert.deepEqual(started, ["0.1", "0.2"]);
});

test("a failed save is reported once and later edits are still saved", async () => {
  const saves: string[] = [];
  const errors: unknown[] = [];
  const saver = createOptionsSaver(
    async (edits) => {
      if (edits[0].value === "bad") throw new Error("in use");
      saves.push(edits[0].value);
    },
    (error) => errors.push(error),
    DELAY,
  );

  saver.queue(option("fov", "bad"));
  await saver.flush();
  saver.queue(option("fov", "0.5"));
  await saver.flush();

  assert.deepEqual(errors.map((error) => (error as Error).message), ["in use"]);
  assert.deepEqual(saves, ["0.5"]);
});

test("the error handler can wait for the saver without blocking it", async () => {
  const reloaded = deferred();
  const saver = createOptionsSaver(
    () => Promise.reject(new Error("in use")),
    () => void saver.flush().then(reloaded.resolve),
    DELAY,
  );

  saver.queue(option("fov", "0.1"));
  await saver.flush();
  await reloaded.promise;
});

test("pending edits are known until they are handed to a save", async () => {
  const { saver } = recordingSaver();
  saver.queue(option("fov", "0.1"));
  assert.deepEqual(saver.pending(), [option("fov", "0.1")]);
  await saver.flush();
  assert.deepEqual(saver.pending(), []);
});

test("a long list of profile names is shortened", () => {
  assert.deepEqual(shortenNames(["A"]), { names: "A", more: 0 });
  assert.deepEqual(shortenNames(["A", "B", "C", "D"]), { names: "A, B, C, D", more: 0 });
  assert.deepEqual(shortenNames(["A", "B", "C", "D", "E"]), { names: "A, B, C", more: 2 });
});
