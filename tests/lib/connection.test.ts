import { test } from "node:test";
import assert from "node:assert/strict";
import { isConnectionProblem, whenSlow } from "../../src/lib/connection.ts";

test("an unreachable or broken server is a connection problem", () => {
  assert.equal(isConnectionProblem({ kind: "RequestError(...)", message: "error sending request" }), true);
  assert.equal(isConnectionProblem({ kind: "ApiError", status: 502 }), true);
});

test("a refused request or a missing sign-in is not", () => {
  assert.equal(isConnectionProblem({ kind: "ApiError", status: 401 }), false);
  assert.equal(isConnectionProblem({ kind: "NoToken" }), false);
  assert.equal(isConnectionProblem({ kind: "NoCredentialsError" }), false);
});

test("only a slow answer is reported as slow", async () => {
  let slow = 0;
  await whenSlow(Promise.resolve(), 5, () => slow++);
  await whenSlow(new Promise((done) => setTimeout(done, 20)), 5, () => slow++);
  assert.equal(slow, 1);
});
