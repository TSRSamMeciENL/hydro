import { test } from "node:test";
import assert from "node:assert/strict";
import { HttpError } from "../src/lib/api.ts";
import { countEntries, countTree, fsOp, revealInExplorer, writeFile, type Call } from "../src/lib/fileOps.ts";
import type { TreeEntry } from "../src/lib/api.ts";

interface Sent {
  method: string;
  path: string;
  body: unknown;
}

/** A daemon call that records what the client asked and answers what the test says. */
function calls(answers: unknown[]): { sent: Sent[]; call: Call } {
  const sent: Sent[] = [];
  const call = (async <T>(method: string, path: string, body?: unknown): Promise<T> => {
    sent.push({ method, path, body });
    const answer = answers.shift();
    if (answer instanceof Error) throw answer;
    return answer as T;
  }) as Call;
  return { sent, call };
}

test("saving sends the text and the mtime the viewer was given, and answers what is on disk now", async () => {
  const { sent, call } = calls([{ path: "src/main.rs", size: 9, modified: 1700 }]);
  const written = await writeFile(call, "space-1", "src/main.rs", "fn main()\n", 1699);
  assert.deepEqual(written, { path: "src/main.rs", size: 9, modified: 1700 });
  assert.deepEqual(sent, [
    {
      method: "PUT",
      path: "/spaces/space-1/file",
      body: { path: "src/main.rs", content: "fn main()\n", modified: 1699 },
    },
  ]);
});

test("saving without a known mtime leaves it out, so the daemon overwrites", async () => {
  const { sent, call } = calls([{ path: "a.txt", size: 1, modified: 2 }]);
  await writeFile(call, "s", "a.txt", "x");
  assert.deepEqual(sent[0].body, { path: "a.txt", content: "x" });
});

test("a save that lost the race keeps the 409 and its exact text", async () => {
  const { call } = calls([new HttpError(409, "file changed on disk")]);
  await assert.rejects(writeFile(call, "s", "a.txt", "x", 1), (e: Error) => {
    assert.ok(e instanceof HttpError);
    assert.equal((e as HttpError).status, 409);
    assert.equal(e.message, "file changed on disk");
    return true;
  });
});

test("tree operations post their op and leave the answer alone", async () => {
  const { sent, call } = calls([
    { name: "a.txt", path: "src/a.txt", dir: false, size: 0 },
    undefined,
    { name: "c", path: "src/c", dir: true, size: 0 },
  ]);
  const created = await fsOp(call, "s", { op: "create", path: "src/a.txt" });
  assert.deepEqual(created, { name: "a.txt", path: "src/a.txt", dir: false, size: 0 });
  assert.equal(await fsOp(call, "s", { op: "delete", path: "src/a.txt", recursive: true }), null);
  await fsOp(call, "s", { op: "rename", path: "src/b", to: "src/c" });
  assert.deepEqual(sent, [
    { method: "POST", path: "/spaces/s/fs", body: { op: "create", path: "src/a.txt" } },
    { method: "POST", path: "/spaces/s/fs", body: { op: "delete", path: "src/a.txt", recursive: true } },
    { method: "POST", path: "/spaces/s/fs", body: { op: "rename", path: "src/b", to: "src/c" } },
  ]);
});

test("a rejected tree operation keeps the daemon's status and text", async () => {
  const { call } = calls([new HttpError(409, "target already exists: README.md")]);
  await assert.rejects(fsOp(call, "s", { op: "rename", path: "a", to: "README.md" }), (e: Error) => {
    assert.equal((e as HttpError).status, 409);
    assert.equal(e.message, "target already exists: README.md");
    return true;
  });
});

test("counting what a delete takes away walks the listing without leaving the folder", async () => {
  const listing: Record<string, TreeEntry[]> = {
    "": [
      { name: "src", path: "src", dir: true, size: 0 },
      { name: "README.md", path: "README.md", dir: false, size: 3 },
    ],
    src: [
      { name: "lib", path: "src/lib", dir: true, size: 0 },
      { name: "a.rs", path: "src/a.rs", dir: false, size: 1 },
    ],
    "src/lib": [
      { name: "b.rs", path: "src/lib/b.rs", dir: false, size: 1 },
      { name: "c.rs", path: "src/lib/c.rs", dir: false, size: 1 },
    ],
  };
  const asked: string[] = [];
  const count = await countEntries(async (path) => {
    asked.push(path);
    return listing[path] ?? [];
  }, "src");
  assert.equal(count, 4, "two folders and two files below src");
  assert.deepEqual(asked, ["src", "src/lib"]);

  const bounded = await countEntries(async (path) => listing[path] ?? [], "src", 2);
  assert.equal(bounded, 2, "counting stops at the limit the message calls 'at least'");
});

test("the tree count asks the daemon for everything .gitignore would hide", async () => {
  const { sent, call } = calls([[{ name: "target", path: "target", dir: true, size: 0 }], []]);
  assert.equal(await countTree(call, "s", "target"), 1);
  assert.deepEqual(sent, [
    { method: "GET", path: "/spaces/s/tree?all=1&path=target", body: undefined },
    { method: "GET", path: "/spaces/s/tree?all=1&path=target", body: undefined },
  ]);
});

test("opening a path in the Explorer posts it and leaves the daemon's answer alone", async () => {
  const { sent, call } = calls([{ path: "C:\proyectos\hydro\src", dir: true }]);
  const opened = await revealInExplorer(call, "space-1", "src");
  assert.deepEqual(opened, { path: "C:\proyectos\hydro\src", dir: true });
  assert.deepEqual(sent, [{ method: "POST", path: "/spaces/space-1/reveal", body: { path: "src" } }]);
});

test("a path the daemon refuses keeps its own reason", async () => {
  const { call } = calls([new HttpError(400, "la ruta se sale del espacio")]);
  await assert.rejects(revealInExplorer(call, "s", "../outside.txt"), (e: Error) => {
    assert.ok(e instanceof HttpError);
    assert.equal((e as HttpError).status, 400);
    assert.equal(e.message, "la ruta se sale del espacio");
    return true;
  });
});
