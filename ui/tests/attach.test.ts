import { test, mock } from "node:test";
import assert from "node:assert/strict";
import { attachImage, promptPath } from "../src/lib/attach.ts";

test("an attached image's path is typed as one argument: quoted when it has spaces, then a space, never Enter", () => {
  assert.equal(promptPath("C:\\Users\\ana\\AppData\\Roaming\\hydro\\attachments\\c1\\a1b2-shot.png"), "C:\\Users\\ana\\AppData\\Roaming\\hydro\\attachments\\c1\\a1b2-shot.png ");
  assert.equal(promptPath("C:\\Users\\Ana López\\AppData\\Roaming\\hydro\\attachments\\c1\\a1b2-shot.png"), '"C:\\Users\\Ana López\\AppData\\Roaming\\hydro\\attachments\\c1\\a1b2-shot.png" ');
  assert.ok(!promptPath("C:\\x.png").includes("\r"));
});

test("attachImage posts the file as the only `file` part to the console and resolves with the stored path", async (t) => {
  const calls: { url: string; init: RequestInit }[] = [];
  t.mock.method(globalThis, "fetch", async (url: string, init: RequestInit) => {
    calls.push({ url, init });
    return new Response(JSON.stringify({ path: "C:\\h\\attachments\\c1\\ab-shot.png", name: "ab-shot.png", size: 3 }), { status: 201 });
  });
  const file = new File([new Uint8Array([1, 2, 3])], "shot.png", { type: "image/png" });
  const path = await attachImage("tok", "c1", file, "http://100.64.0.2:7420", "omit");
  assert.equal(path, "C:\\h\\attachments\\c1\\ab-shot.png");
  assert.equal(calls.length, 1);
  assert.equal(calls[0].url, "http://100.64.0.2:7420/api/consoles/c1/attachments");
  assert.equal(calls[0].init.credentials, "omit", "a paired machine's key goes only in the header");
  assert.equal(calls[0].init.method, "POST");
  assert.equal((calls[0].init.headers as Record<string, string>).Authorization, "Bearer tok");
  const form = calls[0].init.body as FormData;
  assert.deepEqual([...form.keys()], ["file"]);
  assert.equal((form.get("file") as File).name, "shot.png");
});

test("in a WSL console attachImage resolves with the Linux path the daemon answers, which promptPath still quotes", async (t) => {
  t.mock.method(globalThis, "fetch", async () =>
    new Response(JSON.stringify({ path: "C:\\Users\\Ana López\\hydro\\attachments\\c1\\ab-shot.png", wsl_path: "/mnt/c/Users/Ana López/hydro/attachments/c1/ab-shot.png", name: "ab-shot.png", size: 3 }), { status: 201 }),
  );
  const path = await attachImage("tok", "c1", new File([new Uint8Array([1])], "shot.png", { type: "image/png" }));
  assert.equal(path, "/mnt/c/Users/Ana López/hydro/attachments/c1/ab-shot.png");
  assert.equal(promptPath(path), '"/mnt/c/Users/Ana López/hydro/attachments/c1/ab-shot.png" ');
});

test("attachImage rejects with the daemon's error text", async (t) => {
  t.mock.method(globalThis, "fetch", async () => new Response('{"error":"only images can be attached (png, jpg, gif, webp)"}', { status: 400, statusText: "Bad Request" }));
  await assert.rejects(attachImage("tok", "c1", new File(["x"], "a.txt")), { message: "only images can be attached (png, jpg, gif, webp)" });
  void mock;
});
