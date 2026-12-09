import { test } from "node:test";
import assert from "node:assert/strict";
import { indexStatus } from "../src/lib/explorer.ts";
import { nextActive } from "../src/lib/tabs.ts";
import { openFileRows, openFiles, type OpenFiles, type OpenFilesAction } from "../src/lib/openFiles.ts";
import type { ChangeKind, GitStatus } from "../src/lib/api.ts";

const tree: OpenFiles = { tabs: [], active: null, viewing: false, sheet: false };
/** Open files close like console tabs: the rule (tabs.ts's `nextActive`) is passed in by the caller. */
const open = (s: OpenFiles, a: OpenFilesAction) => openFiles(s, a, nextActive);
const status = (...files: [string, ChangeKind][]): GitStatus => ({
  branch: "main",
  head: "abc",
  files: files.map(([path, kind]) => ({ path, old_path: null, kind, staged: false, unstaged: true })),
});

test("opening a file adds its chip once, at the end, shows it and closes the sheet", () => {
  let s = open(tree, { type: "open", path: "a.ts" });
  s = open(s, { type: "open", path: "b.ts" });
  assert.deepEqual(s, { tabs: ["a.ts", "b.ts"], active: "b.ts", viewing: true, sheet: false });
  s = open({ ...s, sheet: true }, { type: "open", path: "a.ts" });
  assert.deepEqual(s, { tabs: ["a.ts", "b.ts"], active: "a.ts", viewing: true, sheet: false }, "picked from the sheet");
});

test("closing a chip shows its neighbour; closing the last one goes back to the tree and closes the sheet", () => {
  const two: OpenFiles = { tabs: ["a.ts", "b.ts"], active: "a.ts", viewing: true, sheet: true };
  assert.deepEqual(open(two, { type: "close", path: "a.ts" }), { tabs: ["b.ts"], active: "b.ts", viewing: true, sheet: true });
  const one: OpenFiles = { tabs: ["b.ts"], active: "b.ts", viewing: true, sheet: true };
  assert.deepEqual(open(one, { type: "close", path: "b.ts" }), tree);
});

test("close all empties the chips, closes the sheet and shows the tree", () => {
  const s: OpenFiles = { tabs: ["a.ts", "b.ts"], active: "b.ts", viewing: true, sheet: true };
  assert.deepEqual(open(s, { type: "closeAll" }), tree);
});

test("the open files sheet opens only while files are open", () => {
  const one: OpenFiles = { tabs: ["a.ts"], active: "a.ts", viewing: true, sheet: false };
  assert.equal(open(one, { type: "sheet", open: true }).sheet, true);
  assert.equal(open({ ...one, sheet: true }, { type: "sheet", open: false }).sheet, false);
  assert.equal(open(tree, { type: "sheet", open: true }).sheet, false);
});

test("sheet rows show the file, its folder or the project root, its git state and the one on screen", () => {
  const git = indexStatus(status(["ui/src/App.svelte", "modified"], ["new.md", "untracked"]));
  assert.deepEqual(openFileRows(["ui/src/App.svelte", "new.md", "crates/x/lib.rs"], "new.md", git), [
    { path: "ui/src/App.svelte", name: "App.svelte", folder: "ui/src", status: "modificado", active: false },
    { path: "new.md", name: "new.md", folder: "raíz del proyecto", status: "nuevo", active: true },
    { path: "crates/x/lib.rs", name: "lib.rs", folder: "crates/x", status: null, active: false },
  ]);
});
