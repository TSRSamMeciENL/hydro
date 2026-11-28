// The console's context bar (odd/tasks/sidebar-redesign.md S3, artboard design/hydro-sidebar/01 cases 1 and 5-6): the
// branch, a "N changes" button only while files are changed, a "#N open" button only while the branch has an open or
// draft pull request, then the agent and its activity. On a narrow desktop window the two buttons give way to the
// Terminal · Files · Changes N · History · PRs N switch at the right end of the bar.
import { test } from "node:test";
import assert from "node:assert/strict";
import { changesButton, contextModel, modeEntries, openPr, prButton } from "../src/lib/contextBar.ts";
import { branchLabel, changedLabel, statusText } from "../src/lib/sidebar.ts";
import type { PullRequest } from "../src/lib/api.ts";

const pr = (over: Partial<PullRequest> = {}): PullRequest => ({
  number: 42,
  title: "feat(ui): collapsible left sidebar",
  author: "tools-perseo",
  state: "open",
  draft: false,
  head: "feat/left-sidebar",
  base: "master",
  head_sha: "b22636f",
  updated_at: "2026-11-21T13:58:00Z",
  url: "https://github.com/perseo/proyect-hydro/pull/42",
  body: "The left drawer gets a collapse button.",
  ...over,
});

test("the PR button shows only the open pull request of the branch on screen", () => {
  const list = [pr({ number: 1, head: "fix/hooks" }), pr({ number: 2, state: "closed" }), pr({ number: 42 })];
  assert.equal(openPr(list, "feat/left-sidebar")?.number, 42);
  assert.equal(openPr(list, "feat/left-sidebar")?.title, "feat(ui): collapsible left sidebar");
  assert.equal(openPr([pr({ number: 7, head: "feat/left-sidebar", state: "merged" })], "feat/left-sidebar"), null, "merged is not open");
  assert.equal(openPr([pr({ number: 7, head: "other" })], "feat/left-sidebar"), null, "another branch's PR is not this branch's");
  assert.equal(openPr(list, null), null, "a detached HEAD or a folder without git has no branch");
  assert.equal(openPr(null, "feat/left-sidebar"), null, "GitHub not set up, or the list not fetched yet");
  assert.equal(openPr([], "feat/left-sidebar"), null);
});

test("a draft pull request on the branch counts as open, and the button says draft", () => {
  assert.equal(openPr([pr({ draft: true })], "feat/left-sidebar")?.number, 42);
  assert.deepEqual(prButton(pr({ draft: true })), { number: 42, state: "draft", text: "#42 borrador", label: "PR #42, borrador" });
});

test("the changes button shows only while files are changed, in the singular for one", () => {
  assert.equal(changesButton(0), null, "a clean tree has no changes button");
  assert.equal(changesButton(undefined), null, "the count is fetched with the git status");
  assert.equal(changesButton(null), null);
  assert.deepEqual(changesButton(1), { count: 1, text: "1 cambio", label: "Cambios: 1 archivo, abrir en el centro" });
  assert.deepEqual(changesButton(7), { count: 7, text: "7 cambios", label: "Cambios: 7 archivos, abrir en el centro" });
});

test("the PR button reads #N and its state; without a pull request there is none", () => {
  assert.deepEqual(prButton(pr()), { number: 42, state: "open", text: "#42 abierto", label: "PR #42, abierto" });
  assert.equal(prButton(null), null);
});

test("the context bar keeps both buttons on a wide window and hides them on a narrow one", () => {
  const wide = contextModel({ changed: 7, prs: [pr()], branch: "feat/left-sidebar", narrow: false });
  assert.equal(wide.buttons, true);
  assert.deepEqual(wide.changes, changesButton(7));
  assert.deepEqual(wide.pr, prButton(pr()));
  assert.equal(wide.branch, "feat/left-sidebar");
  const narrow = contextModel({ changed: 7, prs: [pr()], branch: "feat/left-sidebar", narrow: true });
  assert.equal(narrow.buttons, false, "the mode switch carries the counts there");
  assert.equal(narrow.changes?.count, 7, "the count is still known: the switch shows it");
  assert.equal(narrow.pr?.number, 42);
});

test("the context bar without changes or a PR shows neither button", () => {
  const bar = contextModel({ changed: 0, prs: [pr({ head: "other" })], branch: "master", narrow: false });
  assert.equal(bar.changes, null);
  assert.equal(bar.pr, null);
  assert.equal(bar.buttons, true);
});

test("the narrow mode switch lists the five views, with the counts of Changes and PRs", () => {
  assert.deepEqual(modeEntries(7, 2), [
    { key: "terminal", label: "Terminal", count: null },
    { key: "files", label: "Archivos", count: null },
    { key: "changes", label: "Cambios", count: 7 },
    { key: "history", label: "Historial", count: null },
    { key: "prs", label: "PRs", count: 2 },
  ]);
  assert.deepEqual(modeEntries(1, 1).map((e) => e.count), [null, null, 1, null, 1]);
  assert.deepEqual(modeEntries(0, 0).map((e) => e.count), [null, null, null, null, null], "no zero badge");
  assert.deepEqual(modeEntries(null, null).map((e) => e.count), [null, null, null, null, null]);
});

test("the phone's status line keeps the helpers it draws: branch, changed files and the activity", () => {
  assert.deepEqual(branchLabel("main"), { text: "main", title: "Rama main" });
  assert.deepEqual(branchLabel(null), { text: "—", title: "Sin rama: no es una carpeta git, o HEAD separado (detached)" });
  assert.deepEqual(changedLabel(3), { text: "±3", title: "3 archivos cambiados" });
  assert.equal(changedLabel(0), null);
  const c = { id: "c1", title: "shell", exited: false } as Parameters<typeof statusText>[1];
  const agent = { kind: "pi", label: "Pi", state: "working" as const, activity: { text: "Editing App.svelte", since: new Date().toISOString() } };
  assert.equal(statusText(agent, c, Date.now()).title, "Editing App.svelte");
  assert.equal(statusText(null, c, Date.now()).text, "shell");
});
