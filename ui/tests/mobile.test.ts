import { test } from "node:test";
import assert from "node:assert/strict";
import {
  back,
  backTo,
  depth,
  home,
  leadAgent,
  loadNav,
  machineProjects,
  project,
  projectDetail,
  projectLine,
  reconcile,
  saveNav,
  withTab,
  type Nav,
} from "../src/lib/mobile.ts";
import type { Console, Space } from "../src/lib/api.ts";

const store = (init: Record<string, string> = {}) => {
  const data = new Map(Object.entries(init));
  return { data, getItem: (k: string) => data.get(k) ?? null, setItem: (k: string, v: string) => void data.set(k, v) };
};
const con = (id: string, kind?: string, state?: "working" | "waiting"): Console => ({
  id,
  space_id: "s",
  title: id,
  exited: false,
  pid: 1,
  agent: kind ? { kind, label: kind, pid: 2, state: state ?? "working" } : null,
});
const space = (...consoles: Console[]): Space => ({ id: "s", name: "proj", cwd: "/p", consoles });

test("the phone starts on the machines screen", () => {
  assert.deepEqual(home(), { screen: "home", section: "machines" });
  assert.deepEqual(loadNav(store()), { screen: "home", section: "machines" });
});

test("a machine opens its projects and a project opens on its consoles", () => {
  assert.deepEqual(machineProjects("local"), { screen: "projects", machine: "local" });
  assert.deepEqual(project("local", "s1"), { screen: "project", machine: "local", space: "s1", tab: "consoles" });
  assert.deepEqual(project("local", "s1", "files"), { screen: "project", machine: "local", space: "s1", tab: "files" });
});

test("the project's bottom navigation switches tabs and keeps the machine and project", () => {
  assert.deepEqual(withTab(project("local", "s1"), "review"), { screen: "project", machine: "local", space: "s1", tab: "review" });
  const projects = machineProjects("local");
  assert.equal(withTab(projects, "files"), projects, "outside a project a tab changes nothing");
});

test("Agents is a tab of the open project, saved and restored with it", () => {
  assert.deepEqual(withTab(project("local", "s1"), "agents"), { screen: "project", machine: "local", space: "s1", tab: "agents" });
  const s = store();
  saveNav(s, project("local", "s1", "agents"));
  assert.deepEqual(loadNav(s), project("local", "s1", "agents"));
});

test("the phone header always says which machine and project an agent is in", () => {
  assert.equal(projectLine("DESKTOP-1", "proyect-hydro"), "DESKTOP-1 › proyect-hydro");
  assert.equal(projectLine(undefined, "proyect-hydro"), "proyect-hydro");
});

test("back goes project → its machine's projects → machines; other sections go back to machines", () => {
  assert.deepEqual(back(project("m2", "s1", "history")), { screen: "projects", machine: "m2" });
  assert.deepEqual(back(machineProjects("m2")), home());
  assert.deepEqual(back(home("settings")), home());
  assert.deepEqual(back(home()), home(), "machines is the start: nothing before it");
});

test("browser back returns to the depth of the history entry it lands on", () => {
  assert.deepEqual([depth(home("agents")), depth(machineProjects("m")), depth(project("m", "s"))], [0, 1, 2]);
  assert.deepEqual(backTo(project("m", "s"), 1), machineProjects("m"));
  assert.deepEqual(backTo(project("m", "s"), 0), home());
  assert.deepEqual(backTo(machineProjects("m"), 2), machineProjects("m"), "never goes forward");
});

test("a project or machine that is gone sends the phone back to the closest screen that still exists", () => {
  const here = project("local", "s1", "files");
  assert.deepEqual(reconcile(here, ["local"], ["s2"]), machineProjects("local"));
  assert.deepEqual(reconcile(here, ["other"], ["s1"]), home());
  assert.deepEqual(reconcile(machineProjects("gone"), ["local"], []), home());
  assert.equal(reconcile(here, ["local"], ["s1"]), here, "still there: the same object");
  assert.equal(reconcile(here, ["local"], null), here, "spaces not loaded yet: nothing to check");
});

test("the place on the phone is saved and restored; anything unreadable starts on machines", () => {
  const s = store();
  saveNav(s, project("local", "s1", "review"));
  assert.deepEqual(loadNav(s), project("local", "s1", "review"));
  saveNav(s, home("settings"));
  assert.deepEqual(loadNav(s), home("settings"));
  for (const bad of ["{", "null", '{"screen":"project","machine":"m"}', '{"screen":"home","section":"files"}', '{"screen":"project","machine":"m","space":"s","tab":"x"}']) {
    const key = [...s.data.keys()][0];
    assert.deepEqual(loadNav(store({ [key]: bad })), home(), bad);
  }
});

test("a project row reads branch and consoles", () => {
  assert.equal(projectDetail("feat/phase6", 3), "feat/phase6 · 3 consolas");
  assert.equal(projectDetail("main", 1), "main · 1 consola");
  assert.equal(projectDetail(null, 0), "sin consolas");
});

test("a project row shows the agent waiting for you, else the first agent, else none", () => {
  assert.equal(leadAgent(space(con("a", "claude"), con("b", "pi", "waiting")))?.kind, "pi");
  assert.equal(leadAgent(space(con("a"), con("b", "codex")))?.kind, "codex");
  assert.equal(leadAgent(space(con("a"))), null);
});
