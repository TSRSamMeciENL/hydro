// The phone's Agents tab (phase 13, S6): the agents of every machine, grouped by machine.
import { test } from "node:test";
import assert from "node:assert/strict";
import { agentsByMachine, byProject } from "../src/lib/agents.ts";
import { machineAgents, type Machine } from "../src/lib/machines.ts";
import type { AgentState, Console, Space } from "../src/lib/api.ts";

const con = (id: string, state?: AgentState): Console => ({
  id,
  space_id: "s",
  title: id,
  exited: false,
  pid: 1,
  agent: state ? { kind: "pi", label: "Pi", pid: 2, state } : null,
});
const space = (id: string, consoles: Console[]): Space => ({ id, name: id, cwd: `C:\\${id}`, consoles }) as Space;
const machine = (id: string, current = false): Machine => ({ id, name: id, os: null, version: null, url: `http://${id}`, current });
const ids = (groups: ReturnType<typeof agentsByMachine>) => groups.map((g) => [g.machine.id, g.agents.map((a) => a.console.id)]);

test("each machine's agents, in machine order, the ones waiting for you first; this machine uses its own spaces", () => {
  const groups = agentsByMachine(
    [machine("local", true), machine("pc")],
    [space("a", [con("l1", "working"), con("l2", "waiting")])],
    { pc: { spaces: [space("b", [con("p1", "done")])] } },
    machineAgents,
  );
  assert.deepEqual(ids(groups), [
    ["local", ["l2", "l1"]],
    ["pc", ["p1"]],
  ]);
  assert.equal(groups[1].agents[0].space.id, "b");
});

test("a linked machine never opened shows its running agents from what its probe fetched", () => {
  const groups = agentsByMachine([machine("pc"), machine("laptop")], [], {
    pc: { spaces: [space("x", [con("p1", "working"), con("shell")])] },
    laptop: { spaces: [space("y", [con("q1", "starting")])] },
  }, machineAgents);
  assert.deepEqual(ids(groups), [
    ["pc", ["p1"]],
    ["laptop", ["q1"]],
  ]);
});

test("machines without agents, offline ones (no spaces) and not yet probed ones get no group", () => {
  const groups = agentsByMachine([machine("local", true), machine("off"), machine("new"), machine("idle")], [space("a", [con("shell")])], {
    off: { spaces: null },
    idle: { spaces: [space("z", [con("sh")])] },
  }, machineAgents);
  assert.deepEqual(groups, []);
});

test("a machine's agents are grouped by project, the project with an agent waiting for you first", () => {
  const groups = agentsByMachine(
    [machine("local", true)],
    [space("a", [con("a1", "working")]), space("b", [con("b1", "done"), con("b2", "waiting")]), space("c", [con("c1", "working"), con("c2", "working")])],
    {},
    machineAgents,
  );
  const projects = byProject(groups[0].agents);
  assert.deepEqual(projects.map((p) => [p.space.id, p.agents.map((a) => a.console.id)]), [
    ["b", ["b2", "b1"]],
    ["a", ["a1"]],
    ["c", ["c1", "c2"]],
  ]);
});
