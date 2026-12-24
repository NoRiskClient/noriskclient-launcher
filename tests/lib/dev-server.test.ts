import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { isUsualDevServer, normalizeDevServer } from "../../src/lib/dev-server.ts";

const hosts: Record<string, string | null> = JSON.parse(
  readFileSync(new URL("../../src-tauri/tests/fixtures/dev_server_hosts.json", import.meta.url), "utf8"),
);

test("the window accepts exactly the hosts the launcher accepts", () => {
  for (const [typed, expected] of Object.entries(hosts)) {
    assert.equal(normalizeDevServer(typed), expected, JSON.stringify(typed));
  }
});

test("only a name below a developer counts as a usual dev server", () => {
  assert.equal(isUsualDevServer("feature.developer.noriskclient.dev"), true);
  assert.equal(isUsualDevServer("developer.noriskclient.dev"), false);
  assert.equal(isUsualDevServer("feature.developer.noriskclient.dev.example.com"), false);
});
