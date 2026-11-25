// The desktop sidebar and the console status line (phase 18 T4, artboard 06): avatar chips, Windows/WSL groups,
// branch labels, waiting badges and the short elapsed time of an agent's activity.
import { test } from "node:test";
import assert from "node:assert/strict";
import { branchLabel, changedLabel, elapsedShort, groupSpaces, projectAvatar, spaceBadge } from "../src/lib/sidebar.ts";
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

test("Windows spaces form 'This computer', then one group per WSL distro in first-seen order, each with its count", () => {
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
      [null, "This computer", ["a", "b"]],
      ["Ubuntu-24.04", "Ubuntu-24.04", ["u1", "u2"]],
      ["Debian", "Debian", ["d1"]],
    ],
  );
});

test("an empty group is never listed: only WSL spaces give no 'This computer', no spaces give no group", () => {
  assert.deepEqual(groupSpaces([space("u", "\\\\wsl.localhost\\Ubuntu\\x")], wslDistro).map((g) => g.label), ["Ubuntu"]);
  assert.deepEqual(groupSpaces([], wslDistro), []);
  assert.deepEqual(groupSpaces([space("a")], wslDistro).map((g) => [g.label, g.spaces.length]), [["This computer", 1]]);
});

test("the daemon's Space.wsl wins over the path when both exist", () => {
  const [g] = groupSpaces([space("u", "\\\\wsl.localhost\\ubuntu\\x", { wsl: { distro: "Ubuntu", path: "/x" } })], wslDistro);
  assert.equal(g.distro, "Ubuntu");
});

test("the branch at the right of a project row: the name, a dash without one, nothing while unknown", () => {
  assert.deepEqual(branchLabel("feat/pair-qr"), { text: "feat/pair-qr", title: "Branch feat/pair-qr" });
  assert.deepEqual(branchLabel(null), { text: "—", title: "No branch: not a git folder, or a detached HEAD" });
  assert.deepEqual(branchLabel(undefined), { text: "", title: "" });
});

test("a project's badge counts the agents waiting for you; else a working dot; starting and idle show nothing", () => {
  const s = (...states: AgentState[]) => space("p", undefined, { consoles: states.map((st, i) => con(`c${i}`, st)) });
  assert.deepEqual(spaceBadge(s("working", "waiting", "waiting"), machineStatus), { tone: "waiting", count: 2, text: "2 need you" });
  assert.deepEqual(spaceBadge(s("waiting"), machineStatus), { tone: "waiting", count: 1, text: "1 needs you" });
  assert.deepEqual(spaceBadge(s("working", "idle", "working"), machineStatus), { tone: "working", count: 2, text: "2 working" });
  assert.equal(spaceBadge(s("starting", "idle"), machineStatus), null);
  assert.equal(spaceBadge(space("empty"), machineStatus), null);
});

test("the short elapsed time of an activity: seconds, minutes, hours, days; nothing without a valid time", () => {
  const now = Date.parse("2026-11-25T12:00:00Z");
  assert.equal(elapsedShort("2026-11-25T11:59:45Z", now), "15s");
  assert.equal(elapsedShort("2026-11-25T11:58:00Z", now), "2m");
  assert.equal(elapsedShort("2026-11-25T11:00:01Z", now), "59m");
  assert.equal(elapsedShort("2026-11-25T11:00:00Z", now), "1h");
  assert.equal(elapsedShort("2026-11-24T12:00:00Z", now), "1d");
  assert.equal(elapsedShort("2026-11-25T12:00:30Z", now), "0s");
  assert.equal(elapsedShort("not a date", now), "");
  assert.equal(elapsedShort(undefined, now), "");
});

test("the status line's changed count: ±n with its tooltip, nothing when clean or unknown", () => {
  assert.deepEqual(changedLabel(7), { text: "±7", title: "7 changed files" });
  assert.deepEqual(changedLabel(1), { text: "±1", title: "1 changed file" });
  assert.equal(changedLabel(0), null);
  assert.equal(changedLabel(undefined), null);
});
