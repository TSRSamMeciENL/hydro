import { test } from "node:test";
import assert from "node:assert/strict";
import type { Console } from "../src/lib/api.ts";
import { unsavedMessage } from "../src/lib/fileEdit.ts";
import type { CenterFiles } from "../src/lib/tabs.ts";
import { absolutePath, askReveal, closeFiles, closeQuestion, crumbParts, discardQuestion, fileTabTitle, filterRows, listRows, announceMoved, onMoved, onReveal, pathsUnder, revealSteps, rovingIndex, stripOrder } from "../src/lib/tabStrip.ts";

const con = (id: string, title: string, agent?: { label: string; state: "working" | "waiting" | "idle" }): Console => ({
  id,
  space_id: "s1",
  title,
  exited: false,
  pid: 1,
  agent: agent ? { kind: "claude", label: agent.label, pid: 2, state: agent.state } : null,
});

test("the strip lists the consoles first, then the files in their order", () => {
  assert.deepEqual(stripOrder(["c1", "c2"], { files: ["a.ts", "b.ts"], file: null }), [{ console: "c1" }, { console: "c2" }, { file: "a.ts" }, { file: "b.ts" }]);
  assert.deepEqual(stripOrder([], { files: [], file: null }), []);
});

test("close others closes every other file tab, never a console, and shows the tab it was asked on", () => {
  const c: CenterFiles = { files: ["a.ts", "b.ts", "p.ts"], file: "a.ts", preview: "p.ts" };
  assert.deepEqual(closeFiles(c, "others", "b.ts", new Set(["a.ts"])), { files: { files: ["b.ts"], file: "b.ts" }, closing: ["a.ts", "p.ts"], dirty: ["a.ts"] });
  const onConsole: CenterFiles = { files: ["a.ts", "b.ts"], file: null };
  assert.deepEqual(closeFiles(onConsole, "others", "b.ts", new Set()), { files: { files: ["b.ts"], file: null }, closing: ["a.ts"], dirty: [] }, "the console stays on screen");
});

test("close to the right closes the file tabs after it; the one on screen stays unless it is closed", () => {
  const c: CenterFiles = { files: ["a.ts", "b.ts", "c.ts", "d.ts"], file: "a.ts" };
  assert.deepEqual(closeFiles(c, "right", "b.ts", new Set(["d.ts", "z.ts"])), { files: { files: ["a.ts", "b.ts"], file: "a.ts" }, closing: ["c.ts", "d.ts"], dirty: ["d.ts"] });
  assert.deepEqual(closeFiles({ ...c, file: "d.ts", preview: "b.ts" }, "right", "b.ts", new Set()).files, { files: ["a.ts", "b.ts"], file: "b.ts", preview: "b.ts" });
  assert.deepEqual(closeFiles(c, "right", "d.ts", new Set()), { files: c, closing: [], dirty: [] }, "nothing to its right");
});

test("closing several dirty tabs asks once and names them; one dirty tab asks the usual question", () => {
  assert.deepEqual(discardQuestion(["ui/src/a.ts"], unsavedMessage), unsavedMessage("a.ts"));
  assert.deepEqual(discardQuestion(["a.ts", "lib/b.rs", "c.md"], unsavedMessage), {
    title: "¿Descartar los cambios?",
    message: "3 archivos tienen cambios sin guardar: a.ts, b.rs, c.md. Se perderán si los cierras ahora.",
    confirm: "Descartar",
    danger: true,
  });
});

// The question comes BEFORE anything closes (phase 18 A1): a Cancel must leave every tab where it was, so the strip
// decides with this and only then closes.
test("closing one file tab asks the standard question before it closes, and only when it holds unsaved text", () => {
  assert.deepEqual(closeQuestion(["ui/src/a.ts"], new Set(["ui/src/a.ts"]), unsavedMessage), {
    dirty: ["ui/src/a.ts"],
    question: unsavedMessage("a.ts"),
  }, "the ✕, a middle click, Delete/Ctrl+W and the menu's Close name that file");
  assert.deepEqual(closeQuestion(["b.ts"], new Set(["a.ts"]), unsavedMessage), { dirty: [], question: null }, "a clean tab never asks");
  assert.deepEqual(closeQuestion([], new Set(["a.ts"]), unsavedMessage), { dirty: [], question: null });
});

test("close others and Close to the right ask once, naming every unsaved file they would close", () => {
  const c: CenterFiles = { files: ["a.ts", "lib/b.rs", "c.md"], file: "a.ts" };
  const others = closeFiles(c, "others", "c.md", new Set(["a.ts", "lib/b.rs"]));
  assert.deepEqual(closeQuestion(others.closing, new Set(["a.ts", "lib/b.rs"]), unsavedMessage), {
    dirty: ["a.ts", "lib/b.rs"],
    question: discardQuestion(["a.ts", "lib/b.rs"], unsavedMessage),
  }, "the same one question the menu shows, in strip order");
  assert.deepEqual(closeQuestion(others.closing, new Set(), unsavedMessage).question, null, "nothing unsaved in range: no question");
});

test("breadcrumbs are machine › project › folders › file, each folder with its path", () => {
  assert.deepEqual(crumbParts("DESK-1", "hydro", "ui/src/App.svelte"), [
    { kind: "machine", label: "DESK-1" },
    { kind: "project", label: "hydro" },
    { kind: "folder", label: "ui", path: "ui" },
    { kind: "folder", label: "src", path: "ui/src" },
    { kind: "file", label: "App.svelte", path: "ui/src/App.svelte" },
  ]);
  assert.deepEqual(crumbParts(undefined, "hydro", "README.md"), [{ kind: "project", label: "hydro" }, { kind: "file", label: "README.md", path: "README.md" }], "no machine name: no machine part");
});

test("revealing a path opens every folder above it, top first", () => {
  assert.deepEqual(revealSteps("ui/src/lib/tabs.ts"), ["ui", "ui/src", "ui/src/lib"]);
  assert.deepEqual(revealSteps("README.md"), []);
});

test("a reveal request reaches a tree mounted later once, and a mounted tree at once", () => {
  askReveal("ui/src/a.ts", false);
  const got: string[] = [];
  const off = onReveal((r) => got.push(`${r.path}:${r.dir}`));
  assert.deepEqual(got, ["ui/src/a.ts:false"], "the pending request is delivered on subscribe");
  askReveal("ui", true);
  assert.deepEqual(got, ["ui/src/a.ts:false", "ui:true"]);
  off();
  const late: string[] = [];
  onReveal((r) => late.push(r.path))();
  assert.deepEqual(late, [], "a delivered request is not delivered again");
});

test("arrow keys move between tabs with wrap-around, Home and End jump; other keys do not move", () => {
  assert.equal(rovingIndex(0, "ArrowRight", 3), 1);
  assert.equal(rovingIndex(2, "ArrowRight", 3), 0);
  assert.equal(rovingIndex(0, "ArrowLeft", 3), 2);
  assert.equal(rovingIndex(1, "Home", 3), 0);
  assert.equal(rovingIndex(1, "End", 3), 2);
  assert.equal(rovingIndex(1, "Enter", 3), null);
  assert.equal(rovingIndex(0, "ArrowRight", 0), null);
});

test("copy path joins the project folder and the file with the folder's own separator", () => {
  assert.equal(absolutePath("C:\\dev\\hydro\\", "ui/src/a.ts"), "C:\\dev\\hydro\\ui\\src\\a.ts");
  assert.equal(absolutePath("\\\\wsl.localhost\\Ubuntu\\home\\me\\p", "a.ts"), "\\\\wsl.localhost\\Ubuntu\\home\\me\\p\\a.ts");
  assert.equal(absolutePath("/home/me/p", "src/a.ts"), "/home/me/p/src/a.ts");
});

test("the list of all tabs shows consoles then files, with the waiting agent, dirty files and the one on screen", () => {
  const consoles = [con("c1", "api-work", { label: "Claude Code", state: "waiting" }), con("c2", "pwsh")];
  const rows = listRows(consoles, "c1", { files: ["ui/lib/a.ts", "b.md"], file: "b.md" }, new Set(["ui/lib/a.ts"]));
  assert.deepEqual(rows, [
    { tab: { console: "c1" }, label: "Claude Code", detail: "api-work", waiting: true, dirty: false, active: false },
    { tab: { console: "c2" }, label: "pwsh", detail: "consola", waiting: false, dirty: false, active: false },
    { tab: { file: "ui/lib/a.ts" }, label: "a.ts", detail: "ui/lib", waiting: false, dirty: true, active: false },
    { tab: { file: "b.md" }, label: "b.md", detail: ".", waiting: false, dirty: false, active: true },
  ]);
  assert.equal(listRows(consoles, "c2", { files: [], file: null }, new Set())[1].active, true, "the console on screen when no file is");
  assert.deepEqual(filterRows(rows, " A.T ").map((r) => r.label), ["a.ts"]);
  assert.deepEqual(filterRows(rows, "ui/").map((r) => r.label), ["a.ts"], "the folder matches too");
  assert.equal(filterRows(rows, "").length, 4);
});

// A console the user named (odd/tasks/console-tabs.md S5): its name is the label, its automatic title the detail.
test("the list of all tabs labels a named console with its name, its automatic title as the detail", () => {
  const consoles = [
    { ...con("c1", "api-work", { label: "Claude Code", state: "waiting" }), name: "Backend" },
    { ...con("c2", "pwsh"), name: "  Deploy  " },
    { ...con("c3", "pwsh"), name: "   " },
  ];
  assert.deepEqual(
    listRows(consoles, null, { files: [], file: null }, new Set()).map((r) => [r.label, r.detail]),
    [
      ["Backend", "api-work"],
      ["Deploy", "pwsh"],
      ["pwsh", "consola"],
    ],
  );
});

test("a file tab's tooltip is its full path and says preview or unsaved", () => {
  assert.equal(fileTabTitle("ui/a.ts", false, false), "ui/a.ts");
  assert.equal(fileTabTitle("ui/a.ts", true, false), "ui/a.ts · vista previa: el siguiente clic en Archivos la reemplaza; haz doble clic o edita para conservarla");
  assert.equal(fileTabTitle("ui/a.ts", false, true), "ui/a.ts · cambios sin guardar");
});

test("Files tells the tab owner what a rename or a delete moved; only listeners at that moment hear it", () => {
  const heard: unknown[] = [];
  announceMoved({ space: "s1", from: "early.ts", to: null });
  const off = onMoved((m) => heard.push(m));
  assert.deepEqual(heard, [], "nothing is replayed: tabs mounted later read the tree as it is");
  announceMoved({ space: "s1", from: "ui/a.ts", to: "ui/b.ts" });
  announceMoved({ space: "s1", from: "ui/old", to: null });
  off();
  announceMoved({ space: "s1", from: "x", to: "y" });
  assert.deepEqual(heard, [{ space: "s1", from: "ui/a.ts", to: "ui/b.ts" }, { space: "s1", from: "ui/old", to: null }]);
});

test("the tabs under a deleted path are itself and everything inside it, never a sibling sharing the prefix", () => {
  assert.deepEqual(pathsUnder(["a", "a/x.ts", "ab", "ab/x.ts", "src/a"], "a"), ["a", "a/x.ts"]);
  assert.deepEqual(pathsUnder(["a/x.ts"], "a/b"), []);
  assert.deepEqual(pathsUnder([], "a"), []);
});
