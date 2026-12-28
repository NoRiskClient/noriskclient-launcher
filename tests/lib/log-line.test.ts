import assert from "node:assert/strict";
import { test } from "node:test";
import { parseLogLine } from "../../src/lib/log-line.ts";

test("a vanilla line shows time, thread, level and message", () => {
  assert.deepEqual(parseLogLine("[12:34:56] [Render thread/WARN]: Missing texture"), {
    timestamp: "12:34:56",
    thread: "Render thread",
    level: "WARN",
    message: "Missing texture",
  });
});

test("a NeoForge line with a source and a long timestamp shows only the time of day", () => {
  const parsed = parseLogLine("[21Dec2026 12:00:01.123] [main/INFO] [net.neoforged/]: Loading");
  assert.equal(parsed.timestamp, "12:00:01");
  assert.equal(parsed.message, "Loading");
});

test("a stack trace line is a continuation without its own level", () => {
  assert.deepEqual(parseLogLine("\tat net.minecraft.Main.main(Main.java:1)  "), {
    timestamp: null,
    thread: null,
    level: null,
    message: "\tat net.minecraft.Main.main(Main.java:1)",
  });
});

test("an unknown level stays unknown instead of guessing", () => {
  assert.equal(parseLogLine("[12:00:00] [main/FATAL]: boom").level, null);
});
