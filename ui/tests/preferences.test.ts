import { test, type TestContext } from "node:test";
import assert from "node:assert/strict";
import { api, HttpError } from "../src/lib/api.ts";
import { getPreferences, onPreferences, setPreferences } from "../src/lib/prefs.ts";

interface Call {
  url: string;
  method: string;
  body: string | null;
  auth: string | null;
}

/** Answers each request in turn, recording what the client sent. */
function daemon(t: TestContext, answers: (() => Response)[]): Call[] {
  const calls: Call[] = [];
  t.mock.method(
    globalThis,
    "fetch",
    (async (input: string, init: RequestInit) => {
      const headers = (init.headers ?? {}) as Record<string, string>;
      calls.push({ url: String(input), method: init.method ?? "", body: (init.body as string) ?? null, auth: headers.Authorization });
      const answer = answers.shift();
      if (!answer) throw new Error("unexpected request");
      return answer();
    }) as typeof fetch,
  );
  return calls;
}

const json = (body: unknown) => () => new Response(JSON.stringify(body), { status: 200 });

test("the preference is read from the daemon, and a daemon that has no such route hides ignored files", async (t) => {
  const calls = daemon(t, [json({ show_ignored: true }), () => new Response('{"error":"not found"}', { status: 404 })]);
  assert.deepEqual(await getPreferences(api, "key"), { show_ignored: true });
  assert.deepEqual(await getPreferences(api, "key"), { show_ignored: false }, "an older daemon answers 404");
  assert.deepEqual(
    calls.map((c) => [c.method, c.url, c.auth]),
    [
      ["GET", "/api/preferences", "Bearer key"],
      ["GET", "/api/preferences", "Bearer key"],
    ],
  );
});

test("a real failure while reading the preference is not mistaken for an older daemon", async (t) => {
  daemon(t, [() => new Response('{"error":"boom"}', { status: 500 })]);
  await assert.rejects(getPreferences(api, "key"), (e: Error) => {
    assert.ok(e instanceof HttpError, "a status is kept on the error");
    assert.equal((e as HttpError).status, 500);
    assert.equal(e.message, "boom");
    return true;
  });
});

test("saving a preference is a PUT that every listener hears", async (t) => {
  const calls = daemon(t, [json({ show_ignored: true }), json({ show_ignored: false }), json({ show_ignored: true })]);
  const heard: boolean[] = [];
  const off = onPreferences((p) => heard.push(p.show_ignored));

  assert.deepEqual(await setPreferences(api, "key", { show_ignored: true }), { show_ignored: true });
  assert.deepEqual(await setPreferences(api, "key", { show_ignored: false }), { show_ignored: false });
  off();
  assert.deepEqual(await setPreferences(api, "key", { show_ignored: true }), { show_ignored: true });
  assert.equal(heard.join(","), "true,false", "a listener that unsubscribed hears nothing more");

  assert.deepEqual(
    calls.map((c) => [c.method, c.url, c.body]),
    [
      ["PUT", "/api/preferences", '{"show_ignored":true}'],
      ["PUT", "/api/preferences", '{"show_ignored":false}'],
      ["PUT", "/api/preferences", '{"show_ignored":true}'],
    ],
  );
});

test("a rejected save reaches no listener", async (t) => {
  daemon(t, [() => new Response('{"error":"body must be {\\"show_ignored\\": true|false}"}', { status: 400 })]);
  const heard: boolean[] = [];
  const off = onPreferences((p) => heard.push(p.show_ignored));
  await assert.rejects(setPreferences(api, "key", { show_ignored: true }), { message: 'body must be {"show_ignored": true|false}' });
  off();
  assert.deepEqual(heard, []);
});
