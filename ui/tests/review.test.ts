import { test } from "node:test";
import assert from "node:assert/strict";
import { commitAgent, consoleLabel, consoleStatus, idleLabel, splitPath } from "../src/lib/review.ts";
import type { CommitInfo, ConsoleProcess } from "../src/lib/api.ts";

const commit = (author: string, body = ""): CommitInfo => ({
  sha: "b22636f0",
  short: "b22636f",
  author,
  date: "2026-11-21T13:58:00Z",
  parents: ["a"],
  subject: "fix: something",
  body,
});

const proc = (over: Partial<ConsoleProcess>): ConsoleProcess => ({
  console_id: "c1",
  space_id: "s1",
  space_name: "hydro",
  title: "shell",
  pid: 10,
  exited: false,
  idle_secs: 0,
  cpu: 0,
  memory: 0,
  processes: [],
  agent: null,
  ...over,
});

test("changed-file rows show the folder muted and the file name: dir keeps its trailing slash", () => {
  assert.deepEqual(splitPath("ui/src/lib/History.svelte"), { dir: "ui/src/lib/", name: "History.svelte" });
  assert.deepEqual(splitPath("README.md"), { dir: "", name: "README.md" });
});

test("a commit by an agent, or co-authored by one, shows that agent's icon; people show none", () => {
  assert.equal(commitAgent(commit("Pi")), "pi");
  assert.equal(commitAgent(commit("Claude")), "claude");
  assert.equal(commitAgent(commit("codex-bot")), "codex", "an agent name inside the author's name counts");
  assert.equal(commitAgent(commit("Francisco Lopez", "Body.\n\nCo-Authored-By: Claude <noreply@anthropic.com>")), "claude");
  assert.equal(commitAgent(commit("Francisco Lopez", "co-authored-by: Gemini CLI <x@y>")), "gemini", "the trailer is case-insensitive");
  assert.equal(commitAgent(commit("Francisco Lopez")), null);
  assert.equal(commitAgent(commit("Pierre")), null, "agent names match whole words only");
  assert.equal(commitAgent(commit("Ana", "Mentions claude in the text but has no trailer")), null);
});

test("console status chip: exited, the agent's own state, active output, or quiet", () => {
  assert.equal(consoleStatus(proc({ exited: true, agent: { kind: "pi", label: "Pi", pid: 1, state: "working" } })), "exited");
  assert.equal(consoleStatus(proc({ agent: { kind: "pi", label: "Pi", pid: 1, state: "waiting" }, idle_secs: 0 })), "waiting");
  assert.equal(consoleStatus(proc({ agent: { kind: "pi", label: "Pi", pid: 1, state: "working" }, idle_secs: 90 })), "working");
  assert.equal(consoleStatus(proc({ idle_secs: 4 })), "working");
  assert.equal(consoleStatus(proc({ idle_secs: 5 })), "idle");
  assert.equal(consoleStatus(proc({ idle_secs: null })), "idle");
});

test("Processes chip of a starting agent reads Starting", () => {
  const c = proc({ agent: { kind: "pi", label: "Pi", pid: 1, state: "starting" }, idle_secs: 0 });
  assert.equal(consoleStatus(c), "starting");
  assert.equal(consoleLabel(c), "Iniciando");
});

test("Processes chip of an idle agent reads Idle, with no working dot", () => {
  const c = proc({ agent: { kind: "pi", label: "Pi", pid: 1, state: "idle" }, idle_secs: 0 });
  assert.equal(consoleStatus(c), "idle");
  assert.equal(consoleLabel(c), "Inactivo");
});

test("Processes chip of a failed turn reads Error, in its own red chip", () => {
  const c = proc({ agent: { kind: "pi", label: "Pi", pid: 1, state: "error" }, idle_secs: 0 });
  assert.equal(consoleStatus(c), "error");
  assert.equal(consoleLabel(c), "Error");
});

test("Processes chip keeps Needs you for waiting agents and the idle wording for the rest", () => {
  assert.equal(consoleLabel(proc({ agent: { kind: "pi", label: "Pi", pid: 1, state: "waiting" } })), "Te necesita");
  assert.equal(consoleLabel(proc({ agent: { kind: "pi", label: "Pi", pid: 1, state: "working" }, idle_secs: 0 })), "activa ahora");
  assert.equal(consoleLabel(proc({ idle_secs: 59 })), "en silencio 59 s");
  assert.equal(consoleLabel(proc({ exited: true, agent: { kind: "pi", label: "Pi", pid: 1, state: "starting" } })), "finalizada");
});

test("console idle label keeps the previous wording of the Processes page", () => {
  assert.equal(idleLabel(proc({ exited: true })), "finalizada");
  assert.equal(idleLabel(proc({ idle_secs: null })), "aún sin salida");
  assert.equal(idleLabel(proc({ idle_secs: 4 })), "activa ahora");
  assert.equal(idleLabel(proc({ idle_secs: 59 })), "en silencio 59 s");
  assert.equal(idleLabel(proc({ idle_secs: 3599 })), "en silencio 59 min");
  assert.equal(idleLabel(proc({ idle_secs: 7200 })), "en silencio 2 h");
});
