import { test } from "node:test";
import assert from "node:assert/strict";
import {
  gitMark,
  gutterMarks,
  ignoredPaths,
  indentLevels,
  indexStatus,
  isMarkdown,
  markdownMode,
  rowStatus,
  treeRows,
} from "../src/lib/explorer.ts";
import { closeTab, openTab } from "../src/lib/tabs.ts";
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
  assert.deepEqual(closeTab(["a", "b", "c"], "b", "b"), { tabs: ["a", "c"], active: "c" });
  assert.deepEqual(closeTab(["a", "b", "c"], "c", "c"), { tabs: ["a", "b"], active: "b" });
  assert.deepEqual(closeTab(["a", "b", "c"], "a", "c"), { tabs: ["b", "c"], active: "c" });
  assert.deepEqual(closeTab(["a"], "a", "a"), { tabs: [], active: null });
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
