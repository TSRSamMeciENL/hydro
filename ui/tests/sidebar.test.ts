// The desktop sidebar and the console status line (phase 18 T4, artboard 06): avatar chips, Windows/WSL groups,
// branch labels, waiting badges and the short elapsed time of an agent's activity.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { agentRows, branchLabel, changedLabel, consoleChip, elapsedShort, groupSpaces, matchesProject, needYou, projectAvatar, projectRow, questionBar, showsProjectFilter, spaceBadge, statusText } from "../src/lib/sidebar.ts";
import { repoName, worktreeEntries } from "../src/lib/worktrees.ts";
import { wslDistro } from "../src/lib/wsl.ts";
import { machineStatus } from "../src/lib/machines.ts";
import type { AgentState, Console, Space } from "../src/lib/api.ts";

const con = (id: string, state?: AgentState): Console => ({
  id,
  space_id: "s",
  title: id,
  exited: false,
  pid: 1,
  agent: state ? { kind: "pi", label: "Pi", pid: 2, state } : null,
});
const space = (id: string, cwd = `C:\\dev\\${id}`, extra: Partial<Space> = {}): Space => ({ id, name: id, cwd, consoles: [], ...extra });

test("the avatar chip takes the first letters of the first two words, lowercase, as artboard 06 draws it", () => {
  assert.equal(projectAvatar("hydro-app"), "ha");
  assert.equal(projectAvatar("notes-api"), "na");
  assert.equal(projectAvatar("billing_flow v2"), "bf");
  assert.equal(projectAvatar("Perseo Docs"), "pd");
  assert.equal(projectAvatar("a.b.c"), "ab");
});

test("a one-word name gives its first two letters; a short or empty one what it has", () => {
  assert.equal(projectAvatar("exports"), "ex");
  assert.equal(projectAvatar("Hydro"), "hy");
  assert.equal(projectAvatar("x"), "x");
  assert.equal(projectAvatar("--x--"), "x");
  assert.equal(projectAvatar(""), "?");
  assert.equal(projectAvatar("--"), "?");
  assert.equal(projectAvatar("ñandú-éxito"), "ñé");
  assert.equal(projectAvatar("😀😀"), "😀😀");
});

test("Windows spaces form 'Este equipo', then one group per WSL distro in first-seen order, each with its count", () => {
  const groups = groupSpaces([
    space("a"),
    space("u1", "\\\\wsl.localhost\\Ubuntu-24.04\\home\\fl\\u1", { wsl: { distro: "Ubuntu-24.04", path: "/home/fl/u1" } }),
    space("b"),
    space("d1", "\\\\wsl$\\Debian\\srv\\d1"),
    space("u2", "//wsl.localhost/Ubuntu-24.04/home/fl/u2"),
  ], wslDistro);
  assert.deepEqual(
    groups.map((g) => [g.distro, g.label, g.spaces.map((s) => s.id)]),
    [
      [null, "Este equipo", ["a", "b"]],
      ["Ubuntu-24.04", "Ubuntu-24.04", ["u1", "u2"]],
      ["Debian", "Debian", ["d1"]],
    ],
  );
});

test("an empty group is never listed: only WSL spaces give no 'Este equipo', no spaces give no group", () => {
  assert.deepEqual(groupSpaces([space("u", "\\\\wsl.localhost\\Ubuntu\\x")], wslDistro).map((g) => g.label), ["Ubuntu"]);
  assert.deepEqual(groupSpaces([], wslDistro), []);
  assert.deepEqual(groupSpaces([space("a")], wslDistro).map((g) => [g.label, g.spaces.length]), [["Este equipo", 1]]);
});

test("the daemon's Space.wsl wins over the path when both exist", () => {
  const [g] = groupSpaces([space("u", "\\\\wsl.localhost\\ubuntu\\x", { wsl: { distro: "Ubuntu", path: "/x" } })], wslDistro);
  assert.equal(g.distro, "Ubuntu");
});

test("the branch at the right of a project row: the name, a dash without one, nothing while unknown", () => {
  assert.deepEqual(branchLabel("feat/pair-qr"), { text: "feat/pair-qr", title: "Rama feat/pair-qr" });
  assert.deepEqual(branchLabel(null), { text: "—", title: "Sin rama: no es una carpeta git, o HEAD separado (detached)" });
  assert.deepEqual(branchLabel(undefined), { text: "", title: "" });
});

test("a project's badge counts the agents waiting for you; else a working dot; starting and idle show nothing", () => {
  const s = (...states: AgentState[]) => space("p", undefined, { consoles: states.map((st, i) => con(`c${i}`, st)) });
  assert.deepEqual(spaceBadge(s("working", "waiting", "waiting"), machineStatus), { tone: "waiting", count: 2, text: "2 te necesitan" });
  assert.deepEqual(spaceBadge(s("waiting"), machineStatus), { tone: "waiting", count: 1, text: "1 te necesita" });
  assert.deepEqual(spaceBadge(s("working", "idle", "working"), machineStatus), { tone: "working", count: 2, text: "2 trabajando" });
  assert.equal(spaceBadge(s("starting", "idle"), machineStatus), null);
  assert.equal(spaceBadge(space("empty"), machineStatus), null);
});

test("the short elapsed time of an activity: seconds, minutes, hours, days; nothing without a valid time", () => {
  const now = Date.parse("2026-11-25T12:00:00Z");
  assert.equal(elapsedShort("2026-11-25T11:59:45Z", now), "15 s");
  assert.equal(elapsedShort("2026-11-25T11:58:00Z", now), "2 min");
  assert.equal(elapsedShort("2026-11-25T11:00:01Z", now), "59 min");
  assert.equal(elapsedShort("2026-11-25T11:00:00Z", now), "1 h");
  assert.equal(elapsedShort("2026-11-24T12:00:00Z", now), "1 d");
  assert.equal(elapsedShort("2026-11-25T12:00:30Z", now), "0 s");
  assert.equal(elapsedShort("not a date", now), "");
  assert.equal(elapsedShort(undefined, now), "");
});

test("the status line's changed count: ±n with its tooltip, nothing when clean or unknown", () => {
  assert.deepEqual(changedLabel(7), { text: "±7", title: "7 archivos cambiados" });
  assert.deepEqual(changedLabel(1), { text: "±1", title: "1 archivo cambiado" });
  assert.equal(changedLabel(0), null);
  assert.equal(changedLabel(undefined), null);
});

// The redesign (odd/tasks/sidebar-redesign.md S1): a flat agents list read top to bottom, the filter that appears from
// 9 projects, and the "N te necesita" counter of the Agents header.
const ref = (project: string, console: string, state: AgentState, text?: string, since = "2026-11-25T11:58:00Z") => ({
  space: space(project),
  console: { ...con(console, state), title: console },
  agent: { kind: "pi", label: "Pi", pid: 2, state, activity: text ? { text, since } : null },
});

test("the agents row model keeps the daemon's order, top to bottom, with project, console and activity", () => {
  const rows = agentRows([ref("hydro", "console 1", "working", "Editing App.svelte"), ref("web", "api tests", "waiting", "Allow: migrate?")], NOW, (st) => LOOK[st]);
  assert.deepEqual(
    rows.map((r) => [r.project, r.console, r.state, r.activity]),
    [
      ["hydro", "console 1", "working", "Editing App.svelte · 2 min"],
      ["web", "api tests", "waiting", "Allow: migrate? · 2 min"],
    ],
    "the first agent in is the first row under the header, never reversed",
  );
  assert.equal(rows[0].key, "console 1", "the console id keys the row");
  assert.match(rows[0].title, /Editing App.svelte · 2 min/);
});

test("an agent without activity falls back to its state in words, so the second line is never empty", () => {
  const nameless = { space: space("hydro"), console: { ...con("c1", "idle"), title: "pwsh" }, agent: { kind: "pi", label: "Pi", pid: 2, state: "idle" as AgentState } };
  assert.deepEqual(agentRows([nameless], NOW, (st) => LOOK[st]).map((r) => [r.console, r.activity]), [["pwsh", "Inactivo"]]);
  assert.deepEqual(agentRows([], NOW, (st) => LOOK[st]), []);
});

const LOOK = { working: "Trabajando", waiting: "Te necesita", starting: "Iniciando", idle: "Inactivo" } as const;

test("the filter appears from 9 projects and matches a project's name or its path, ignoring case", () => {
  assert.equal(showsProjectFilter(0), false);
  assert.equal(showsProjectFilter(8), false, "case 1 of the artboard draws no filter with 3 projects");
  assert.equal(showsProjectFilter(9), true, "case 2 (18 projects) filters");
  const p = space("proyect-hydro", "C:\\dev\\Proyect-Hydro");
  assert.equal(matchesProject(p, ""), true);
  assert.equal(matchesProject(p, "hydro"), true);
  assert.equal(matchesProject(p, "PROYECT"), true);
  assert.equal(matchesProject(p, "c:\\dev"), true, "the path matches too");
  assert.equal(matchesProject(p, "nothing"), false);
});

test("the Agents header's 'N te necesita' counts waiting agents only, in words that agree with the number", () => {
  assert.equal(needYou(0), "");
  assert.equal(needYou(1), "1 te necesita");
  assert.equal(needYou(2), "2 te necesitan");
});

// T5's corrections against design/hydro-sidebar 01 (its last CSS overrides): an agent row is always 56 px, its two
// lines 22 and 18 px with 8 px padding and no gap between them, and the agent's icon is 26 px.
const drawer = readFileSync(new URL("../src/lib/Drawer.svelte", import.meta.url), "utf8");
const drawerCss = ((drawer.match(/<style>([\s\S]*?)<\/style>/) ?? ["", ""])[1]).replace(/\/\*[\s\S]*?\*\//g, "");
const drawerMarkup = drawer.slice(0, drawer.indexOf("<style>"));
const rule = (selector: string) => drawerCss.match(new RegExp(`\\${selector} \\{[^}]*\\}`))?.[0] ?? "";

test("an agent row is 56 px: two lines of 22 and 18 px, 8 px padding, no row gap, a 26 px icon", () => {
  const row = rule(".alist .nav-item");
  assert.ok(row, "the agent row has its own rule");
  assert.match(row, /grid-template-rows: 22px 18px/, "two lines, 22 and 18 px, as the artboard's last override draws them");
  assert.match(row, /row-gap: 0/, "inheriting .nav-item's 8 px gap made the row 64 px instead of 56");
  assert.match(row, /min-height: 56px/);
  assert.match(row, /padding: 8px 10px/, "8 + 22 + 18 + 8 with no row gap is the artboard's 56 px");
  const icon = rule(".alist .ag");
  assert.match(icon, /width: 26px/, "the agent icon is 26 px");
  assert.match(icon, /height: 26px/);
  assert.match(drawerMarkup, /size=\{26\}/, "AgentIcon is drawn at 26 px, not 24");
});

test("the Agents header reads its 'N te necesita' inline after the count, not pushed to the right edge", () => {
  assert.match(drawerMarkup, /Agentes<\/span>\s*<span class="n">\{agents\.length\}<\/span>\s*\{#if waiting\}/, "label, count, then the need-you line");
  assert.doesNotMatch(rule(".need"), /margin-left: auto/, "margin-left: auto pushed it to the far right of the header");
});

// The phone (phase 18 T6, artboard design/hydro-compact/03): project rows, console chips, the status line above the
// key bar and the question bar above the terminal.
const agent = (state: AgentState, text?: string, since = "2026-11-25T11:58:00Z") => ({
  kind: "claude",
  label: "Claude Code",
  pid: 2,
  state,
  activity: text ? { text, since } : null,
});
const NOW = Date.parse("2026-11-25T12:00:00Z");
const words = (s: AgentState) => ({ working: "Trabajando", waiting: "Te necesita", starting: "Iniciando", idle: "Inactivo" })[s];

test("a phone project row: a waiting lead shows its question, a working one its activity and how long ago", () => {
  const s = space("notes-api", undefined, { consoles: [con("a"), con("b")] });
  assert.deepEqual(projectRow(s, agent("waiting", "Run 3 pending migrations?"), "main", NOW), {
    tone: "waiting",
    text: "Run 3 pending migrations?",
    branch: "main",
    consoles: "2 consolas",
  });
  assert.deepEqual(projectRow(s, agent("working", "Editing ui/src/lib/pairing.ts"), "main", NOW), {
    tone: "working",
    text: "Editing ui/src/lib/pairing.ts · 2 min",
    branch: "main",
    consoles: "2 consolas",
  });
});

test("a waiting lead without a question says it needs a decision; a working one without activity shows the branch line", () => {
  const s = space("p", undefined, { consoles: [con("a")] });
  assert.equal(projectRow(s, agent("waiting"), "dev", NOW).text, "Claude Code necesita una decisión");
  assert.deepEqual(projectRow(s, agent("working"), "dev", NOW), { tone: "working", text: "", branch: "dev", consoles: "1 consola" });
});

test("idle, starting or no lead: no chip, the branch and the console count; no branch outside git or while unknown", () => {
  const s = space("p");
  assert.deepEqual(projectRow(s, agent("idle", "Updated README"), "docs/v2", NOW), { tone: null, text: "", branch: "docs/v2", consoles: "sin consolas" });
  assert.deepEqual(projectRow(s, agent("starting"), null, NOW), { tone: null, text: "", branch: "", consoles: "sin consolas" });
  assert.deepEqual(projectRow(s, null, undefined, NOW), { tone: null, text: "", branch: "", consoles: "sin consolas" });
});

test("a console chip: its title, the agent's icon and state dot, the WSL distro, and a name that says the state in words", () => {
  const c = { ...con("api-work"), agent: agent("working") };
  assert.deepEqual(consoleChip(c, words), { label: "api-work", kind: "claude", dot: "working", wsl: null, name: "api-work, Claude Code: Trabajando" });
  assert.deepEqual(consoleChip({ ...con("bash"), wsl: "Ubuntu-24.04" }, words), {
    label: "bash",
    kind: null,
    dot: null,
    wsl: "Ubuntu-24.04",
    name: "bash, WSL Ubuntu-24.04",
  });
  assert.deepEqual(consoleChip({ ...con("pwsh"), exited: true }, words), { label: "pwsh", kind: null, dot: null, wsl: null, name: "pwsh, finalizada" });
  assert.equal(consoleChip({ ...con("m"), agent: agent("waiting"), wsl: "Debian" }, words).name, "m, Claude Code: Te necesita, WSL Debian");
});

test("the phone status line's right side: the agent's activity and how long ago, else its name, else the console", () => {
  const c = con("api-work");
  assert.deepEqual(statusText(agent("working", "Editing pairing.ts"), c, NOW), { text: "Editing pairing.ts · 2 min", title: "Editing pairing.ts" });
  assert.deepEqual(statusText(agent("working", "Bash: npm test", "bad"), c, NOW), { text: "Bash: npm test", title: "Bash: npm test" });
  assert.deepEqual(statusText(agent("idle"), c, NOW), { text: "Claude Code", title: "Claude Code" });
  assert.deepEqual(statusText(null, c, NOW), { text: "api-work", title: "api-work" });
  assert.deepEqual(statusText(null, { ...c, exited: true }, NOW), { text: "api-work · finalizada", title: "api-work · finalizada" });
});

test("the question bar shows only while the agent waits: its question (or that it needs a decision) and since when", () => {
  assert.deepEqual(questionBar(agent("waiting", "Run 3 pending migrations?", "2026-11-25T11:59:00Z"), NOW), { text: "Run 3 pending migrations?", ago: "1 min" });
  assert.deepEqual(questionBar(agent("waiting"), NOW), { text: "Claude Code necesita una decisión", ago: "" });
  assert.equal(questionBar(agent("working", "Editing"), NOW), null);
  assert.equal(questionBar(agent("idle"), NOW), null);
  assert.equal(questionBar(null, NOW), null);
});

test("worktrees of one repository list under its name; a repo with one open project stays a plain row", () => {
  const spaces = [space("a"), space("hydro"), space("other"), space("hydro-feat"), space("plain"), space("hydro-fix")];
  const repos = { a: "C:/dev/a/.git", hydro: "D:/Varios/hydro/.git", other: null, "hydro-feat": "D:/Varios/hydro/.git", "hydro-fix": "D:/Varios/hydro/.git" };
  assert.deepEqual(
    worktreeEntries(spaces, repos).map((e) => (e.kind === "space" ? e.space.id : [e.name, e.spaces.map((s) => s.id)])),
    ["a", ["hydro", ["hydro", "hydro-feat", "hydro-fix"]], "other", "plain"],
  );
});

test("without repository names (older daemon, not fetched yet, not git) every project stays a plain row", () => {
  const spaces = [space("x"), space("y")];
  assert.deepEqual(worktreeEntries(spaces, {}).map((e) => e.kind), ["space", "space"]);
  assert.deepEqual(worktreeEntries(spaces, { x: null, y: null }).map((e) => e.kind), ["space", "space"]);
  assert.deepEqual(worktreeEntries([], {}), []);
});

test("the repository's name is the folder holding its shared git dir; a bare repo drops the .git suffix", () => {
  assert.equal(repoName("D:/Varios/hydro/.git"), "hydro");
  assert.equal(repoName("D:\\Varios\\hydro\\.git\\"), "hydro");
  assert.equal(repoName("/home/fl/api/.git"), "api");
  assert.equal(repoName("/srv/git/billing.git"), "billing");
  assert.equal(repoName("/srv/git/billing"), "billing");
});
