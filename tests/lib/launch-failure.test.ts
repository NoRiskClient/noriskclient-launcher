import { test } from "node:test";
import assert from "node:assert/strict";
import { launchFailureAction } from "../../src/lib/launch-failure.ts";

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
