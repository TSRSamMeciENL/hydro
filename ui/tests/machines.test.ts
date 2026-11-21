import { test } from "node:test";
import assert from "node:assert/strict";
import { CURRENT, currentMachine, homeSubtitle, machineAgents, machineDetail, machineIcon, machineList, machineStatus, type Machine } from "../src/lib/machines.ts";
import type { Console, Space } from "../src/lib/api.ts";

const loc = { hostname: "100.125.66.87", origin: "http://100.125.66.87:7420" };
const con = (id: string, state?: "working" | "waiting"): Console => ({
  id,
  space_id: "s",
  title: id,
  exited: false,
  pid: 1,
  agent: state ? { kind: "pi", label: "Pi", pid: 2, state } : null,
});
const space = (id: string, ...consoles: Console[]): Space => ({ id, name: id, cwd: "/p", consoles });
const paired = (id: string, url: string): Machine => ({ id, name: id, os: "Ubuntu 24.04", version: "0.9", url, current: false });

test("the machine serving the UI is described by GET /api/machine", () => {
  const m = currentMachine({ name: "fl-pc", os: "Windows 11", version: "0.9.0", url: "http://100.125.66.87:7420" }, loc);
  assert.deepEqual(m, { id: CURRENT, name: "fl-pc", os: "Windows 11", version: "0.9.0", url: "http://100.125.66.87:7420", current: true });
  assert.equal(machineDetail(m), "Windows 11 · 100.125.66.87");
});

test("without that endpoint the machine is named after the host the UI was opened from", () => {
  const m = currentMachine(null, loc);
  assert.deepEqual(m, { id: CURRENT, name: "100.125.66.87", os: null, version: null, url: loc.origin, current: true });
  assert.equal(machineDetail(m), "100.125.66.87");
});

test("the machine list starts with this machine; paired ones follow and never repeat it", () => {
  const me = currentMachine(null, loc);
  assert.deepEqual(machineList(me).map((m) => m.id), [CURRENT]);
  const list = machineList(me, [paired("home-server", "http://100.88.12.4:7420"), paired("dup", loc.origin)]);
  assert.deepEqual(list.map((m) => m.id), [CURRENT, "home-server"]);
});

test("a machine's agents are listed with the ones waiting for you first", () => {
  const agents = machineAgents([space("a", con("1", "working"), con("2")), space("b", con("3", "waiting"))]);
  assert.deepEqual(agents.map((a) => [a.space.id, a.console.id]), [["b", "3"], ["a", "1"]]);
});

test("a machine card says how many agents need you, else how many work, else nothing", () => {
  assert.deepEqual(machineStatus([space("a", con("1", "waiting"), con("2", "working"))]), { tone: "waiting", text: "1 needs you" });
  assert.deepEqual(machineStatus([space("a", con("1", "waiting")), space("b", con("2", "waiting"))]), { tone: "waiting", text: "2 need you" });
  assert.deepEqual(machineStatus([space("a", con("1", "working"), con("2", "working"))]), { tone: "working", text: "2 working" });
  assert.equal(machineStatus([space("a", con("1"))]), null);
});

test("the machines screen subtitle counts machines and what needs you", () => {
  assert.equal(homeSubtitle(1, 0), "1 machine");
  assert.equal(homeSubtitle(3, 1), "3 machines · 1 needs you");
  assert.equal(homeSubtitle(2, 2), "2 machines · 2 need you");
});

test("a machine card's icon: a server for Linux, a terminal otherwise", () => {
  const m = currentMachine(null, loc);
  assert.equal(machineIcon({ ...m, os: "Ubuntu 24.04" }), "i-cpu");
  assert.equal(machineIcon({ ...m, os: "Linux 6.8" }), "i-cpu");
  assert.equal(machineIcon({ ...m, os: "Windows 11" }), "i-terminal");
  assert.equal(machineIcon(m), "i-terminal");
});
