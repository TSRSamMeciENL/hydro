import { test } from "node:test";
import assert from "node:assert/strict";
import {
  focusAfterDelete,
  gitMark,
  gutterMarks,
  ignoredPaths,
  indentLevels,
  indexStatus,
  isMarkdown,
  markdownMode,
  moveCenterFiles,
  movedPath,
  movePaths,
  nameRange,
  revealItem,
  revealKey,
  rowStatus,
  showsReveal,
  treeKey,
  treeRows,
  withDeleted,
} from "../src/lib/explorer.ts";
import { nextActive } from "../src/lib/tabs.ts";
import { closeTab, openTab } from "../src/lib/openFiles.ts";
import type { ChangeKind, DiffLine, FileDiff, GitStatus, TreeEntry } from "../src/lib/api.ts";

const dir = (path: string): TreeEntry => ({ name: path.split("/").pop()!, path, dir: true, size: 0 });
const file = (path: string, size = 1): TreeEntry => ({ name: path.split("/").pop()!, path, dir: false, size });
const status = (...files: [string, ChangeKind][]): GitStatus => ({
  branch: "main",
  head: "abc",
  files: files.map(([path, kind]) => ({ path, old_path: null, kind, staged: false, unstaged: true })),
});

test("git changes map to the explorer letter and color: M amber, U/A green, D red", () => {
  assert.deepEqual(gitMark("modified"), { letter: "M", tone: "mod" });
  assert.deepEqual(gitMark("type_changed"), { letter: "M", tone: "mod" });
  assert.deepEqual(gitMark("renamed"), { letter: "R", tone: "mod" });
  assert.deepEqual(gitMark("untracked"), { letter: "U", tone: "new" });
  assert.deepEqual(gitMark("added"), { letter: "A", tone: "new" });
  assert.deepEqual(gitMark("copied"), { letter: "C", tone: "new" });
  assert.deepEqual(gitMark("deleted"), { letter: "D", tone: "del" });
  assert.deepEqual(gitMark("conflicted"), { letter: "!", tone: "conflict" });
});

test("folders with changes inside get a dot: green when everything inside is new, amber otherwise", () => {
  const git = indexStatus(status(["ui/src/lib/History.svelte", "untracked"], ["ui/src/App.svelte", "modified"], ["README.md", "modified"]));
  assert.deepEqual(git.files.get("ui/src/App.svelte"), { letter: "M", tone: "mod" });
  assert.equal(git.dirs.get("ui/src/lib"), "new");
  assert.equal(git.dirs.get("ui/src"), "mod");
  assert.equal(git.dirs.get("ui"), "mod");
  assert.equal(git.dirs.has(""), false, "the root is not a row");
  assert.equal(indexStatus(null).files.size, 0, "no repository, no marks");
});

test("ignored entries are the ones only the full listing shows", () => {
  const all = [dir("node_modules"), dir("src"), file(".env.local"), file("README.md")];
  const visible = [dir("src"), file("README.md")];
  assert.deepEqual(ignoredPaths(all, visible), ["node_modules", ".env.local"]);
});

const children: Record<string, TreeEntry[]> = {
  "": [dir("crates"), dir("node_modules"), dir("ui"), file("README.md")],
  crates: [dir("crates/hydrod"), file("crates/Cargo.toml")],
  "crates/hydrod": [file("crates/hydrod/api.rs")],
  node_modules: [file("node_modules/x.js")],
  ui: [file("ui/App.svelte"), file("ui/api.ts")],
};
const paths = (rows: { entry: TreeEntry; depth: number }[]) => rows.map((r) => `${r.depth}:${r.entry.path}`);

test("the tree lists expanded folders depth first and marks children of ignored folders as ignored", () => {
  const rows = treeRows(children, { "": true, crates: true, node_modules: true }, "", new Set(["node_modules"]));
  assert.deepEqual(paths(rows), [
    "0:crates", "1:crates/hydrod", "1:crates/Cargo.toml", "0:node_modules", "1:node_modules/x.js", "0:ui", "0:README.md",
  ]);
  assert.deepEqual(rows.filter((r) => r.ignored).map((r) => r.entry.path), ["node_modules", "node_modules/x.js"]);
  assert.deepEqual(rows.filter((r) => r.expanded).map((r) => r.entry.path), ["crates", "node_modules"]);
});

test("the filter keeps matches (any case) and the folders that lead to them, even collapsed ones", () => {
  const rows = treeRows(children, { "": true }, "API", new Set());
  assert.deepEqual(paths(rows), ["0:crates", "1:crates/hydrod", "2:crates/hydrod/api.rs", "0:ui", "1:ui/api.ts"]);
  assert.ok(rows.filter((r) => r.entry.dir).every((r) => r.expanded), "folders on the way are shown open");
  assert.deepEqual(paths(treeRows(children, { "": true }, "  ", new Set())), ["0:crates", "0:node_modules", "0:ui", "0:README.md"], "blank filter shows the tree");
});

test("a row shows its file letter, its folder dot, or the ignored color", () => {
  const git = indexStatus(status(["crates/hydrod/api.rs", "modified"]));
  const row = (entry: TreeEntry, ignored = false) => ({ entry, depth: 0, ignored, expanded: false });
  assert.deepEqual(rowStatus(row(file("crates/hydrod/api.rs")), git), { tone: "mod", letter: "M", dot: false });
  assert.deepEqual(rowStatus(row(dir("crates")), git), { tone: "mod", letter: null, dot: true });
  assert.deepEqual(rowStatus(row(file("README.md")), git), { tone: null, letter: null, dot: false });
  assert.deepEqual(rowStatus(row(dir("node_modules"), true), git), { tone: "ign", letter: null, dot: false });
});

test("opening a file adds a tab at the end once; opening it again keeps the tabs", () => {
  const tabs = ["a.ts"];
  assert.deepEqual(openTab(tabs, "b.ts"), ["a.ts", "b.ts"]);
  assert.deepEqual(openTab(["a.ts", "b.ts"], "a.ts"), ["a.ts", "b.ts"]);
  assert.deepEqual(tabs, ["a.ts"], "the input list is not changed");
});

test("closing the active file tab shows its right neighbour, else its left one; closing another keeps it", () => {
  assert.deepEqual(closeTab(["a", "b", "c"], "b", "b", nextActive), { tabs: ["a", "c"], active: "c" });
  assert.deepEqual(closeTab(["a", "b", "c"], "c", "c", nextActive), { tabs: ["a", "b"], active: "b" });
  assert.deepEqual(closeTab(["a", "b", "c"], "a", "c", nextActive), { tabs: ["b", "c"], active: "c" });
  assert.deepEqual(closeTab(["a"], "a", "a", nextActive), { tabs: [], active: null });
});

const l = (kind: DiffLine["kind"], old: number | null, nu: number | null): DiffLine => ({ kind, old, new: nu, text: "" });
const fileDiff = (...lines: DiffLine[]): FileDiff => ({
  path: "f.ts", old_path: null, kind: "modified", binary: false, additions: 0, deletions: 0,
  hunks: [{ header: "@@", old_start: 1, old_lines: 0, new_start: 1, new_lines: 0, lines }],
});

test("gutter marks: added lines are new, lines replacing removed ones are changed, a removal marks the next line", () => {
  const marks = gutterMarks(fileDiff(
    l("context", 1, 1),
    l("del", 2, null), l("add", null, 2), l("add", null, 3),
    l("context", 3, 4),
    l("add", null, 5),
    l("context", 4, 6),
    l("del", 5, null), l("del", 6, null),
    l("context", 7, 7),
  ));
  assert.deepEqual([...marks].sort((a, b) => a[0] - b[0]), [[2, "mod"], [3, "add"], [5, "add"], [7, "del"]]);
  assert.equal(gutterMarks(null).size, 0, "no diff, no marks");
});

test("indent guides count indentation units: the smallest space step, a tab, and blank lines between", () => {
  assert.deepEqual(indentLevels(["a {", "  b {", "    c", "", "  }", "}"]), { unit: 2, levels: [0, 1, 2, 1, 1, 0] });
  assert.deepEqual(indentLevels(["fn x() {", "\tif y {", "\t\tz", "\t}", "}"]), { unit: 4, levels: [0, 1, 2, 1, 0] });
  assert.deepEqual(indentLevels(["x", "y"]).levels, [0, 0]);
});

test("Markdown files are .md and .markdown, any case", () => {
  assert.equal(isMarkdown("README.md"), true);
  assert.equal(isMarkdown("docs/Guide.MARKDOWN"), true);
  assert.equal(isMarkdown("notes.mdx"), false);
  assert.equal(isMarkdown("md"), false);
  assert.equal(isMarkdown("src/app.ts"), false);
});

test("Markdown opens as Preview on phones and as Code on desktop until a choice is kept on the device", () => {
  assert.equal(markdownMode(null, true), "preview");
  assert.equal(markdownMode(null, false), "code");
  assert.equal(markdownMode("code", true), "code");
  assert.equal(markdownMode("preview", false), "preview");
  assert.equal(markdownMode("junk", false), "code", "an unknown stored value is no choice");
});

// Tree actions (phase 18 T5): deleted-file rows, rename rewrites, the rename selection and the focus after a delete.

test("a file git reports deleted shows as a D row in its open folder, sorted with the other files", () => {
  const rows = withDeleted(treeRows(children, { "": true, ui: true }, "", new Set()), ["ui/Zed.ts", "ui/b.ts", "A.md"], children);
  assert.deepEqual(paths(rows), ["0:crates", "0:node_modules", "0:ui", "1:ui/App.svelte", "1:ui/api.ts", "1:ui/b.ts", "1:ui/Zed.ts", "0:A.md", "0:README.md"]);
  const ghost = rows.find((r) => r.entry.path === "ui/b.ts")!;
  assert.deepEqual(ghost, { entry: { name: "b.ts", path: "ui/b.ts", dir: false, size: 0 }, depth: 1, ignored: false, expanded: false, deleted: true });
  assert.deepEqual(rowStatus(ghost, indexStatus(status(["ui/b.ts", "deleted"]))), { tone: "del", letter: "D", dot: false });
  assert.equal(rows.filter((r) => !r.deleted).length, 6, "listed rows are not marked deleted");
});

test("D rows never duplicate a listed row or each other, and stay out of collapsed, unloaded or missing folders", () => {
  const base = treeRows(children, { "": true, crates: true }, "", new Set());
  const rows = withDeleted(base, ["README.md", "x.ts", "x.ts", "ui/gone.ts", "crates/hydrod/old.rs", "old/dir/f.ts", "crates/new/f.rs"], children);
  assert.deepEqual(rows.filter((r) => r.deleted).map((r) => r.entry.path), ["x.ts"], "README.md is listed; ui is collapsed; crates/hydrod collapsed; old/ and crates/new are not in the tree");
  assert.equal(rows.filter((r) => r.entry.path === "README.md").length, 1);
  const shown = treeRows(children, { "": true, ui: true }, "", new Set());
  assert.equal(withDeleted(shown, ["ui/a.ts"], { "": children[""] }).filter((r) => r.deleted).length, 0, "a folder whose listing is not loaded gets none");
  assert.equal(withDeleted(base, [], children), base, "no deleted files: the same rows");
});

test("with a filter a D row shows only when its name matches and its folder is on screen", () => {
  const rows = withDeleted(treeRows(children, { "": true }, "api", new Set()), ["ui/api-old.ts", "ui/other.ts", "crates/hydrod/api2.rs"], children, "API");
  assert.deepEqual(paths(rows), ["0:crates", "1:crates/hydrod", "2:crates/hydrod/api.rs", "2:crates/hydrod/api2.rs", "0:ui", "1:ui/api-old.ts", "1:ui/api.ts"]);
});

test("a rename moves the path itself and everything under a renamed folder, never a sibling sharing the prefix", () => {
  assert.equal(movedPath("a", "a", "b"), "b");
  assert.equal(movedPath("a/x.ts", "a", "b"), "b/x.ts");
  assert.equal(movedPath("a/deep/y.ts", "a", "docs/b"), "docs/b/deep/y.ts");
  assert.equal(movedPath("ab", "a", "b"), null, "ab is not inside a");
  assert.equal(movedPath("ab/x.ts", "a", "b"), null);
  assert.equal(movedPath("src/a", "a", "b"), null);
  assert.equal(movedPath("other.ts", "a", "b"), null);
  assert.deepEqual(movePaths(["ab.ts", "a.ts", "a.ts/x", "c.ts"], "a.ts", "z.ts"), ["ab.ts", "z.ts", "z.ts/x", "c.ts"]);
  assert.deepEqual(movePaths(["b.ts", "a.ts"], "a.ts", "b.ts"), ["b.ts"], "a tab already on the new path is not doubled");
});

test("the centre's file tabs follow a rename: the list, the file on screen and the preview tab", () => {
  const c = { files: ["ui/a.ts", "ui/ab.ts", "ui/lib/x.ts"], file: "ui/lib/x.ts", preview: "ui/a.ts" };
  assert.deepEqual(moveCenterFiles(c, "ui/lib", "ui/core"), { files: ["ui/a.ts", "ui/ab.ts", "ui/core/x.ts"], file: "ui/core/x.ts", preview: "ui/a.ts" });
  assert.deepEqual(moveCenterFiles(c, "ui/a.ts", "ui/b.ts"), { files: ["ui/b.ts", "ui/ab.ts", "ui/lib/x.ts"], file: "ui/lib/x.ts", preview: "ui/b.ts" });
  assert.deepEqual(moveCenterFiles({ files: ["x"], file: null }, "x", "y"), { files: ["y"], file: null });
  assert.equal(moveCenterFiles(c, "ui/a", "ui/q"), c, "nothing open moved: the same object");
});

test("a file's rename selects its name without the extension; folders and dotfiles select it all", () => {
  assert.deepEqual(nameRange("notes.md", false), [0, 5]);
  assert.deepEqual(nameRange("archive.tar.gz", false), [0, 11]);
  assert.deepEqual(nameRange("Makefile", false), [0, 8]);
  assert.deepEqual(nameRange(".gitignore", false), [0, 10]);
  assert.deepEqual(nameRange("src.v2", true), [0, 6]);
  assert.deepEqual(nameRange("", false), [0, 0]);
});

test("after a delete the focus goes to the next row below what went, else the one above, else nowhere", () => {
  const rows = ["a", "a/x.ts", "a/y", "a/y/z.ts", "ab.ts", "c.ts"];
  assert.equal(focusAfterDelete(rows, "a"), "ab.ts", "a folder takes its rows with it, not ab.ts");
  assert.equal(focusAfterDelete(rows, "a/x.ts"), "a/y");
  assert.equal(focusAfterDelete(rows, "c.ts"), "ab.ts");
  assert.equal(focusAfterDelete(["a", "a/x.ts"], "a"), null);
  assert.equal(focusAfterDelete(rows, "missing"), null);
});

test("tree keys: F2 renames, Delete deletes, Shift+F10 or the menu key opens the menu", () => {
  const k = (key: string, shiftKey = false) => treeKey({ key, shiftKey, ctrlKey: false, altKey: false, metaKey: false });
  assert.equal(k("F2"), "rename");
  assert.equal(k("Delete"), "delete");
  assert.equal(k("F10", true), "menu");
  assert.equal(k("ContextMenu"), "menu");
  assert.equal(k("F10"), null);
  assert.equal(k("Enter"), null);
  assert.equal(treeKey({ key: "Delete", shiftKey: false, ctrlKey: true, altKey: false, metaKey: false }), null, "a modified Delete is left alone");
});

test("Shift+Alt+R asks to open the row in the PC's file manager, and nothing else does", () => {
  const k = (over: Partial<Record<"key" | "shiftKey" | "ctrlKey" | "altKey" | "metaKey", string | boolean>> = {}) =>
    revealKey({ key: "r", shiftKey: true, ctrlKey: false, altKey: true, metaKey: false, ...over } as Parameters<typeof revealKey>[0]);
  assert.equal(k(), true);
  assert.equal(k({ key: "R" }), true, "the shifted letter");
  assert.equal(k({ shiftKey: false }), false, "Alt+R is someone else's");
  assert.equal(k({ altKey: false }), false, "Shift+R is someone else's");
  assert.equal(k({ ctrlKey: true }), false);
  assert.equal(k({ metaKey: true }), false);
  assert.equal(k({ key: "f" }), false);
});

test("the file manager action says what it does, and on which machine when this client is not on it", () => {
  assert.deepEqual(revealItem(true, null), { label: "Abrir en el Explorador", hint: "Shift Alt R" });
  assert.deepEqual(revealItem(false, null), { label: "Mostrar en el Explorador", hint: "Shift Alt R" });
  assert.deepEqual(revealItem(true, "laptop-perseo"), { label: "Abrir en laptop-perseo", hint: "Shift Alt R" });
  assert.deepEqual(revealItem(false, "laptop-perseo"), { label: "Mostrar en laptop-perseo", hint: "Shift Alt R" });
});

test("the file manager action never shows on a phone", () => {
  assert.equal(showsReveal(false), true);
  assert.equal(showsReveal(true), false);
});
