import { test, mock } from "node:test";
import assert from "node:assert/strict";
import { api, errorMessage, errorText } from "../src/lib/api.ts";

test("a failed response says what the daemon said, else its HTTP status and short text body", () => {
  assert.equal(errorText(500, "Internal Server Error", '{"error":"git failed: .git/index: index file smaller than expected"}'), "git failed: .git/index: index file smaller than expected");
  assert.equal(errorText(502, "Bad Gateway", "upstream is down\n"), "HTTP 502 Bad Gateway: upstream is down");
  assert.equal(errorText(500, "Internal Server Error", "<!doctype html><h1>500</h1>"), "HTTP 500 Internal Server Error", "HTML pages are not shown as text");
  assert.equal(errorText(500, "", ""), "HTTP 500", "HTTP/2 has no reason phrase");
  assert.equal(errorText(400, "Bad Request", '{"error":""}'), "HTTP 400 Bad Request", "an empty error falls back to the status");
  assert.equal(errorText(413, "Payload Too Large", '{"message":"x"}'), 'HTTP 413 Payload Too Large: {"message":"x"}');
  assert.equal(errorText(500, "Internal Server Error", "x".repeat(400)), "HTTP 500 Internal Server Error", "long bodies are left out");
});

test("anything thrown becomes non-empty text", () => {
  assert.equal(errorMessage(new Error("git failed: timed out after 30 s")), "git failed: timed out after 30 s");
  assert.equal(errorMessage(new TypeError("")), "TypeError");
  assert.equal(errorMessage("boom"), "boom");
  assert.equal(errorMessage(undefined), "Error desconocido");
  assert.equal(errorMessage(null), "Error desconocido");
});

test("api() rejects with the daemon's error, the status of a non-JSON answer, or why the request never arrived", async (t) => {
  const answers: (() => Promise<Response>)[] = [
    async () => new Response('{"error":"git failed: bad object HEAD"}', { status: 500, statusText: "Internal Server Error" }),
    async () => new Response("", { status: 504, statusText: "Gateway Timeout" }),
    async () => new Response("not json", { status: 200 }),
    async () => {
      throw new TypeError("Failed to fetch");
    },
  ];
  t.mock.method(globalThis, "fetch", () => answers.shift()!());
  await assert.rejects(api("t", "GET", "/spaces/1/git/status"), { message: "git failed: bad object HEAD" });
  await assert.rejects(api("t", "GET", "/spaces/1/git/diff"), { message: "HTTP 504 Gateway Timeout" });
  await assert.rejects(api("t", "GET", "/spaces/1/git/diff"), (e: Error) => e.message.startsWith("Respuesta inválida de hydrod (HTTP 200): "));
  await assert.rejects(api("t", "GET", "/spaces/1/git/diff"), { message: "No se puede llegar a hydrod: Failed to fetch" });
  void mock;
});
