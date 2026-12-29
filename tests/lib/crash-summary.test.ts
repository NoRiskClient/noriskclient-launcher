import assert from "node:assert/strict";
import { test } from "node:test";
import { statusMessageText, summaryText } from "../../src/components/modals/crash-analysis-presenter.ts";
import type { CrashAction, CrashCheckResult } from "../../src/types/crash-analysis.ts";

const disable = (target: string): CrashAction => ({ type: "disable_mod", target, scope: "profile", source: "auto" });

const result = (summary: string | null): CrashCheckResult => ({
  logId: "log",
  classification: "third-party",
  known: false,
  source: "auto",
  status: null,
  title: null,
  summary,
  statusMessage: null,
  actions: [disable("sodium"), disable("iris")],
  blamer: null,
  rootCause: null,
  culpritMods: [],
});

const t = ((key: string, values: { mods: string }) => `${key}: ${values.mods}`) as never;

test("asks to disable one mod only when the backend offers a choice", () => {
  assert.equal(
    summaryText(result("These mods can't run together — disable one of them."), t),
    "crash_analysis.summary.disable_one: sodium / iris",
  );
});

test("asks to disable every mod when each of them has to go", () => {
  const expected = "crash_analysis.summary.disable_all: sodium, iris";
  assert.equal(summaryText(result(null), t), expected);
  assert.equal(summaryText(result("These mods aren't compatible with this Minecraft version. Disable them to fix the crash."), t), expected);
});

test("names the full memory instead of saying that nothing is known", () => {
  const memoryFull: CrashCheckResult = { ...result(null), classification: "general", actions: [], memoryFull: "game" };
  const key = ((name: string) => name) as never;
  assert.equal(summaryText(memoryFull, key), "crash_analysis.summary.memory_full");
  assert.equal(statusMessageText(memoryFull, key), null);
  assert.equal(statusMessageText({ ...memoryFull, memoryFull: null }, key), "crash_analysis.status.logged");
});
