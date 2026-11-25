import { test } from "node:test";
import assert from "node:assert/strict";
import { closeCenterTab, loadCenter, NO_FILES, openCenterFile, pickCenterConsole, pinCenterFile, pruneCenter, saveCenter, type CenterFiles } from "../src/lib/tabs.ts";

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

// Preview tabs (phase 18 S4, artboard 08 state 16): one preview slot per space, italic in the strip.
test("a single click opens a preview tab; the next one replaces it in the same place", () => {
  let c = openCenterFile({ files: ["a.ts", "b.ts"], file: "b.ts" }, "p.ts", true);
  assert.deepEqual(c, { files: ["a.ts", "b.ts", "p.ts"], file: "p.ts", preview: "p.ts" });
  c = openCenterFile({ ...c, files: ["a.ts", "p.ts", "b.ts"] }, "q.ts", true);
  assert.deepEqual(c, { files: ["a.ts", "q.ts", "b.ts"], file: "q.ts", preview: "q.ts" }, "the preview slot keeps its place");
});

test("opening a file that is already open only focuses it, kept or preview", () => {
  const c: CenterFiles = { files: ["a.ts", "p.ts"], file: "p.ts", preview: "p.ts" };
  assert.deepEqual(openCenterFile(c, "a.ts", true), { files: ["a.ts", "p.ts"], file: "a.ts", preview: "p.ts" }, "a kept tab stays kept");
  assert.deepEqual(openCenterFile(c, "p.ts", true), c, "a second single click leaves it a preview");
});

test("opening to keep (double click, a link, another view) adds a kept tab or keeps the preview one", () => {
  const c: CenterFiles = { files: ["a.ts", "p.ts"], file: "a.ts", preview: "p.ts" };
  assert.deepEqual(openCenterFile(c, "n.ts"), { files: ["a.ts", "p.ts", "n.ts"], file: "n.ts", preview: "p.ts" }, "a new kept tab leaves the preview");
  assert.deepEqual(openCenterFile(c, "p.ts"), { files: ["a.ts", "p.ts"], file: "p.ts" }, "the preview tab is kept");
});

test("pinning keeps the preview tab (double click on it, its first edit); other tabs do not change", () => {
  const c: CenterFiles = { files: ["a.ts", "p.ts"], file: "a.ts", preview: "p.ts" };
  assert.deepEqual(pinCenterFile(c, "p.ts"), { files: ["a.ts", "p.ts"], file: "a.ts" });
  assert.equal(pinCenterFile(c, "a.ts"), c, "already kept: the same object");
});

test("closing or picking keeps the preview slot unless it is the tab closed", () => {
  const c: CenterFiles = { files: ["a.ts", "p.ts"], file: "p.ts", preview: "p.ts" };
  assert.deepEqual(pickCenterConsole(c), { files: ["a.ts", "p.ts"], file: null, preview: "p.ts" });
  assert.deepEqual(closeCenterTab(c, ["c1"], "c1", { file: "a.ts" }), { files: { files: ["p.ts"], file: "p.ts", preview: "p.ts" }, console: "c1" });
  assert.deepEqual(closeCenterTab(c, ["c1"], "c1", { file: "p.ts" }), { files: { files: ["a.ts"], file: "a.ts" }, console: "c1" });
});

test("the preview slot is saved; tabs saved without it (older clients) load as kept tabs", () => {
  const s = store();
  saveCenter(s, { s1: { files: ["a.ts", "p.ts"], file: "a.ts", preview: "p.ts" } });
  assert.deepEqual(loadCenter(s), { s1: { files: ["a.ts", "p.ts"], file: "a.ts", preview: "p.ts" } });
  const old = JSON.stringify({ s1: { files: ["a.ts"], file: "a.ts" } });
  assert.deepEqual(loadCenter(store({ "hydro.centerFiles": old })), { s1: { files: ["a.ts"], file: "a.ts" } });
  const odd = JSON.stringify({ s1: { files: ["a.ts"], file: null, preview: "gone.ts" }, s2: { files: ["b.ts"], file: null, preview: 3 } });
  assert.deepEqual(loadCenter(store({ "hydro.centerFiles": odd })), { s1: { files: ["a.ts"], file: null }, s2: { files: ["b.ts"], file: null } });
});
