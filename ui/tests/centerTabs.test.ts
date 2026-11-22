import { test } from "node:test";
import assert from "node:assert/strict";
import { closeCenterTab, loadCenter, NO_FILES, openCenterFile, pickCenterConsole, pruneCenter, saveCenter, type CenterFiles } from "../src/lib/tabs.ts";

/** An in-memory stand-in for localStorage. */
function store(initial: Record<string, string> = {}) {
  const data = new Map(Object.entries(initial));
  return { data, getItem: (k: string) => data.get(k) ?? null, setItem: (k: string, v: string) => void data.set(k, v) };
}

test("opening a file adds its center tab once, after the others, and puts it on screen", () => {
  let c = openCenterFile(NO_FILES, "a.ts");
  c = openCenterFile(c, "b.ts");
  assert.deepEqual(c, { files: ["a.ts", "b.ts"], file: "b.ts" });
  assert.deepEqual(openCenterFile(c, "a.ts"), { files: ["a.ts", "b.ts"], file: "a.ts" }, "an open file keeps its place");
  assert.deepEqual(NO_FILES, { files: [], file: null }, "the input is not changed");
});

test("picking a console tab shows the console and keeps the file tabs open", () => {
  assert.deepEqual(pickCenterConsole({ files: ["a.ts"], file: "a.ts" }), { files: ["a.ts"], file: null });
});

test("closing the file on screen shows its right neighbour, else its left one, which may be a console", () => {
  const two: CenterFiles = { files: ["a.ts", "b.ts"], file: "a.ts" };
  assert.deepEqual(closeCenterTab(two, ["c1"], "c1", { file: "a.ts" }), { files: { files: ["b.ts"], file: "b.ts" }, console: "c1" });
  const last: CenterFiles = { files: ["a.ts", "b.ts"], file: "b.ts" };
  assert.deepEqual(closeCenterTab(last, ["c1"], "c1", { file: "b.ts" }), { files: { files: ["a.ts"], file: "a.ts" }, console: "c1" });
  const only: CenterFiles = { files: ["a.ts"], file: "a.ts" };
  assert.deepEqual(closeCenterTab(only, ["c1", "c2"], "c1", { file: "a.ts" }), { files: NO_FILES, console: "c2" }, "the console just left of it");
  assert.deepEqual(closeCenterTab(only, [], null, { file: "a.ts" }), { files: NO_FILES, console: null });
});

test("closing a tab that is not on screen keeps the one that is", () => {
  const c: CenterFiles = { files: ["a.ts", "b.ts"], file: "b.ts" };
  assert.deepEqual(closeCenterTab(c, ["c1"], "c1", { file: "a.ts" }), { files: { files: ["b.ts"], file: "b.ts" }, console: "c1" });
  assert.deepEqual(closeCenterTab(c, ["c1", "c2"], "c2", { console: "c1" }), { files: c, console: "c2" });
  const onConsole: CenterFiles = { files: ["a.ts"], file: null };
  assert.deepEqual(closeCenterTab(onConsole, ["c1"], "c1", { file: "a.ts" }), { files: NO_FILES, console: "c1" });
});

test("closing the console on screen shows its right neighbour, a file tab after the last console", () => {
  const c: CenterFiles = { files: ["a.ts"], file: null };
  assert.deepEqual(closeCenterTab(c, ["c1", "c2"], "c1", { console: "c1" }), { files: c, console: "c2" });
  assert.deepEqual(closeCenterTab(c, ["c1", "c2"], "c2", { console: "c2" }), { files: { files: ["a.ts"], file: "a.ts" }, console: "c1" });
  assert.deepEqual(closeCenterTab(NO_FILES, ["c1", "c2"], "c2", { console: "c2" }), { files: NO_FILES, console: "c1" }, "no files: as before");
});

test("open file tabs are saved per space and restored after a reload", () => {
  const s = store();
  saveCenter(s, { s1: { files: ["a.ts", "b.ts"], file: "b.ts" }, s2: { files: ["x.md"], file: null }, s3: NO_FILES });
  assert.deepEqual(loadCenter(s), { s1: { files: ["a.ts", "b.ts"], file: "b.ts" }, s2: { files: ["x.md"], file: null } }, "spaces without files are not kept");
});

test("missing or broken saved file tabs restore as none", () => {
  assert.deepEqual(loadCenter(store()), {});
  assert.deepEqual(loadCenter(store({ "hydro.centerFiles": "{" })), {});
  assert.deepEqual(loadCenter(store({ "hydro.centerFiles": "[1]" })), {});
  const odd = JSON.stringify({ s1: { files: ["a.ts", 3], file: "gone.ts" }, s2: { files: "a" }, s3: null });
  assert.deepEqual(loadCenter(store({ "hydro.centerFiles": odd })), { s1: { files: ["a.ts"], file: null } });
});

test("file tabs of spaces that no longer exist are dropped", () => {
  const state = { s1: { files: ["a.ts"], file: "a.ts" }, gone: { files: ["b.ts"], file: null } };
  assert.deepEqual(pruneCenter(state, ["s1", "s2"]), { s1: { files: ["a.ts"], file: "a.ts" } });
  assert.equal(pruneCenter(state, ["s1", "gone"]), state, "the same object when nothing is dropped");
});
