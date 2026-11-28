import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { closeCenterFiles, closeCenterTab, loadCenter, moveDirty, NO_FILES, openCenterFile, pickCenterConsole, pinCenterFile, pruneCenter, saveCenter, type CenterFiles } from "../src/lib/tabs.ts";
import { changesTab, closeReviewTab, escapeReview, openReview, prTab, reviewTab } from "../src/lib/centerTabs.ts";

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

// Tree changes reach the centre strip (phase 18 T4e): a rename moves every open tab, a confirmed delete closes them.
test("unsaved marks of a file or folder follow a rename and go with a delete, inside that space only", () => {
  const d = { "s1\nui/a.ts": true, "s1\nui/ab.ts": true, "s1\nlib/x.ts": true, "s2\nui/a.ts": true };
  assert.deepEqual(moveDirty(d, "s1", "ui/a.ts", "ui/b.ts"), {
    "s1\nui/b.ts": true, "s1\nui/ab.ts": true, "s1\nlib/x.ts": true, "s2\nui/a.ts": true,
  });
  assert.deepEqual(moveDirty(d, "s1", "ui", "src"), {
    "s1\nsrc/a.ts": true, "s1\nsrc/ab.ts": true, "s1\nlib/x.ts": true, "s2\nui/a.ts": true,
  }, "a folder rewrites everything under it, without false prefix matches");
  assert.deepEqual(moveDirty(d, "s1", "ui/a.ts", null), {
    "s1\nui/ab.ts": true, "s1\nlib/x.ts": true, "s2\nui/a.ts": true,
  }, "a delete drops its mark");
  assert.equal(moveDirty(d, "s1", "nope", "x"), d, "nothing moved: the same object");
});

test("a confirmed delete closes its tabs without asking and shows the console when no file is left", () => {
  const c: CenterFiles = { files: ["a.ts", "b.ts", "c.ts"], file: "b.ts", preview: "c.ts" };
  assert.deepEqual(closeCenterFiles(c, ["c1", "c2"], "c1", ["b.ts"]), {
    files: { files: ["a.ts", "c.ts"], file: "c.ts", preview: "c.ts" },
    console: "c1",
  }, "the tab after the removed one takes its place");
  const folder: CenterFiles = { files: ["a/x.ts", "ab.ts", "a/y.ts"], file: "a/y.ts" };
  assert.deepEqual(closeCenterFiles(folder, ["c1"], "c1", ["a/x.ts", "a/y.ts"]), {
    files: { files: ["ab.ts"], file: "ab.ts" },
    console: "c1",
  }, "a folder takes its tabs, not ab.ts, and the tab on screen steps to the strip's left neighbour");
  assert.deepEqual(closeCenterFiles({ files: ["a/x.ts"], file: "a/x.ts" }, ["c1", "c2"], "c2", ["a/x.ts"]), {
    files: NO_FILES,
    console: "c2",
  }, "no file left under the folder: the console on screen shows");
  assert.deepEqual(closeCenterFiles(folder, ["c1"], "c1", ["a/x.ts"]), {
    files: { files: ["ab.ts", "a/y.ts"], file: "a/y.ts" },
    console: "c1",
  }, "a tab that was not on screen leaves the one that was");
  assert.equal(closeCenterFiles(c, ["c1"], "c1", []).files, c, "no paths: the same files object");
});

// The centre's review tabs (odd/tasks/sidebar-redesign.md S3, artboard design/hydro-sidebar/01 cases 3-4): the context
// bar's "N changes" opens the changed files and the diff as a "Changes N" tab next to the consoles, "#N open" the
// branch's pull request as a "#N" tab, and its × or Esc returns to the console. The console and file tabs keep their
// own model (tabs.ts, above) and the right panel keeps its four views.
test("the changes button opens the Changes tab; the PR button opens that pull request's own tab", () => {
  assert.deepEqual(changesTab(), { view: "changes" });
  assert.deepEqual(prTab(42), { view: "pr", number: 42 });
  assert.deepEqual(prTab(7), { view: "pr", number: 7 });
});

test("opening a review tab replaces the one on screen; opening the same one changes nothing", () => {
  const changes = changesTab();
  assert.deepEqual(openReview(null, changes), changes);
  assert.deepEqual(openReview(changes, prTab(42)), { view: "pr", number: 42 }, "the PR takes the changes tab's place");
  assert.deepEqual(openReview(prTab(42), changes), changes);
  assert.equal(openReview(changes, changesTab()), changes, "asking for the tab already open returns the same object");
  const open = prTab(42);
  assert.equal(openReview(open, prTab(42)), open);
});

test("closing the review tab, with its × or Esc, returns to the console; nothing open stays closed", () => {
  assert.deepEqual(escapeReview(changesTab()), { closed: true, review: null });
  assert.deepEqual(escapeReview(prTab(42)), { closed: true, review: null });
  assert.deepEqual(escapeReview(null), { closed: false, review: null }, "with no review tab Esc belongs to the console");
  assert.equal(closeReviewTab(), null);
});

test("the tab is labelled Changes N next to the consoles, and #N for a pull request", () => {
  assert.deepEqual(reviewTab(changesTab(), 7), {
    label: "Cambios 7",
    title: "Cambios: 7 archivos modificados",
    icon: "i-diff",
    closeLabel: "Cerrar cambios",
  });
  assert.deepEqual(reviewTab(changesTab(), 1), { label: "Cambios 1", title: "Cambios: 1 archivo modificado", icon: "i-diff", closeLabel: "Cerrar cambios" });
  assert.deepEqual(reviewTab(changesTab(), null), { label: "Cambios", title: "Cambios: archivos modificados", icon: "i-diff", closeLabel: "Cerrar cambios" }, "the count may not be known yet");
  assert.deepEqual(reviewTab(prTab(42), 7), { label: "#42", title: "PR #42", icon: "i-pr", closeLabel: "Cerrar el PR #42" });
  assert.equal(reviewTab(prTab(42), null).label, "#42", "the PR label does not depend on the changed files");
});

test("App shows the review tab in the centre strip and closes it from the console's bar", () => {
  const src = readFileSync(new URL("../src/App.svelte", import.meta.url), "utf8");
  assert.match(src, /review=\{centerReview\}/, "the strip draws the review tab");
  assert.match(src, /loadCenterChanges/, "the Changes view loads in its own chunk");
  assert.match(src, /loadCenterPr/, "the PR view loads in its own chunk");
  assert.match(src, /escapeReview/, "Esc on the review tab returns to the console");
  assert.match(src, /CenterChanges\.svelte/, "the centre view is its own lazy component");
  assert.match(src, /CenterPr\.svelte/);
});

// T5's correction against design/hydro-sidebar 01 cases 5-6 (S7): on a narrow desktop (761-999 px) the context bar
// with the mode switch sits UNDER the tab strip, not above it.
test("on a narrow desktop the context bar with the mode switch sits under the tab strip", () => {
  const src = readFileSync(new URL("../src/App.svelte", import.meta.url), "utf8");
  const centre = src.slice(src.indexOf('<section class="main">'), src.indexOf('id="center-panel"'));
  const strip = centre.indexOf("{@render consoleTabs(activeSpace)}");
  const bar = centre.indexOf('<div class="ctxbar">');
  assert.ok(strip >= 0, "the centre column draws the tab strip");
  assert.ok(bar >= 0, "the centre column draws the narrow context bar");
  assert.ok(strip < bar, "the tab strip comes first and the context bar under it, as the artboard draws it");
});

test("the right panel keeps its four views beside the centre's review tabs", () => {
  const src = readFileSync(new URL("../src/App.svelte", import.meta.url), "utf8");
  for (const view of ["files", "changes", "history", "prs"]) assert.match(src, new RegExp(`\["${view}", "[A-Za-z]+", "i-`));
  assert.match(src, /loadReview\(\)/, "ReviewPanel still renders the right panel");
});
