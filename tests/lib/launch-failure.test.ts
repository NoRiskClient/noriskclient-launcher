import { test } from "node:test";
import assert from "node:assert/strict";
import { launchFailureAction, missingPackFiles } from "../../src/lib/launch-failure.ts";

test("missing or rejected credentials prompt the sign-in", () => {
  assert.equal(launchFailureAction({ kind: "NoCredentialsError", message: "x" }), "prompt-sign-in");
});

test("unreachable sign-in service asks to retry instead of signing in again", () => {
  assert.equal(launchFailureAction({ kind: "AuthServiceUnavailable", message: "x" }), "retry-later");
});

test("any other failure shows the error", () => {
  assert.equal(launchFailureAction({ kind: "MinecraftAuthenticationError", message: "x" }), "show-error");
  assert.equal(launchFailureAction("plain string error"), "show-error");
  assert.equal(launchFailureAction(undefined), "show-error");
  assert.equal(launchFailureAction(null), "show-error");
});

test("missing pack files are recognised with their names", () => {
  const event = JSON.stringify({ translatableKey: "errors.pack_files_missing", args: ["nrc-owolib, nrc-compat", "HTTP 503"] });
  assert.deepEqual(missingPackFiles(event), ["nrc-owolib", "nrc-compat"]);
});

test("other launch errors are not reported as missing pack files", () => {
  assert.equal(missingPackFiles(JSON.stringify({ translatableKey: "errors.server_unreachable", args: ["host", "refused"] })), null);
  assert.equal(missingPackFiles("Download error: 503"), null);
  assert.equal(missingPackFiles(""), null);
});
