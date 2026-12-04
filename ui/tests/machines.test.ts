import { test } from "node:test";
import assert from "node:assert/strict";
import {
  CURRENT,
  currentMachine,
  homeSubtitle,
  keyForMachine,
  loadPaired,
  machineAgents,
  machineList,
  landedSpace,
  machineState,
  machineStatus,
  pairedMachine,
  savePaired,
  type Machine,
  type PairedEntry,
} from "../src/lib/machines.ts";
import { addPaired, probeMachine, removePaired } from "../src/lib/probe.ts";
import { machineDetail, machineIcon, switchRows } from "../src/lib/devices.ts";
import { api, credentials, eventsSocketUrl, remote, useOrigin } from "../src/lib/api.ts";
import type { AgentState, Console, Space } from "../src/lib/api.ts";

const loc = { hostname: "100.125.66.87", origin: "http://100.125.66.87:7420" };
const con = (id: string, state?: AgentState): Console => ({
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
  assert.deepEqual(machineStatus([space("a", con("1", "waiting"), con("2", "working"))]), { tone: "waiting", text: "1 te necesita" });
  assert.deepEqual(machineStatus([space("a", con("1", "waiting")), space("b", con("2", "waiting"))]), { tone: "waiting", text: "2 te necesitan" });
  assert.deepEqual(machineStatus([space("a", con("1", "working"), con("2", "working"))]), { tone: "working", text: "2 trabajando" });
  assert.equal(machineStatus([space("a", con("1"))]), null);
});

test("a machine card counts only working agents: starting ones are not working yet", () => {
  assert.deepEqual(machineStatus([space("a", con("1", "working"), con("2", "starting"))]), { tone: "working", text: "1 trabajando" });
  assert.equal(machineStatus([space("a", con("1", "starting"))]), null);
});

test("a machine card counts only working agents: idle ones do not work", () => {
  assert.deepEqual(machineStatus([space("a", con("1", "working"), con("2", "idle"))]), { tone: "working", text: "1 trabajando" });
  assert.equal(machineStatus([space("a", con("1", "idle"))]), null);
});

test("the machines screen subtitle counts machines and what needs you", () => {
  assert.equal(homeSubtitle(1, 0), "1 equipo");
  assert.equal(homeSubtitle(3, 1), "3 equipos · 1 te necesita");
  assert.equal(homeSubtitle(2, 2), "2 equipos · 2 te necesitan");
});

test("a machine card's icon: a server for Linux, a terminal otherwise", () => {
  const m = currentMachine(null, loc);
  assert.equal(machineIcon({ ...m, os: "Ubuntu 24.04" }), "i-cpu");
  assert.equal(machineIcon({ ...m, os: "Linux 6.8" }), "i-cpu");
  assert.equal(machineIcon({ ...m, os: "Windows 11" }), "i-terminal");
  assert.equal(machineIcon(m), "i-terminal");
});

const store = (init: Record<string, string> = {}) => {
  const data = new Map(Object.entries(init));
  return { getItem: (k: string) => data.get(k) ?? null, setItem: (k: string, v: string) => void data.set(k, v), data };
};
const entry = (device_id: string, url: string, key = `key-${device_id}`): PairedEntry => ({ url, device_id, key, name: device_id });

test("paired machines are kept per entry in localStorage and survive a reload; junk is ignored", () => {
  const s = store();
  const list = [entry("a", "http://100.88.12.4:7420"), entry("b", "http://100.71.3.90:7420")];
  savePaired(s, list);
  assert.deepEqual(loadPaired(s), list);
  assert.deepEqual(loadPaired(store({ "hydro.machines": "not json" })), []);
  assert.deepEqual(loadPaired(store({ "hydro.machines": JSON.stringify([{ url: "http://a:1" }, entry("ok", "http://b:2"), 7]) })), [entry("ok", "http://b:2")]);
  assert.deepEqual(loadPaired(store()), []);
});

test("linking a machine again replaces its old entry (same address), others stay in order", () => {
  const list = [entry("a", "http://100.88.12.4:7420"), entry("b", "http://100.71.3.90:7420")];
  const again = entry("a2", "http://100.88.12.4:7420", "new-key");
  assert.deepEqual(addPaired(list, again), [again, list[1]]);
  const c = entry("c", "http://100.1.1.1:7420");
  assert.deepEqual(addPaired(list, c), [...list, c]);
});

test("removing a machine forgets its entry and key", () => {
  const s = store();
  const list = [entry("a", "http://100.88.12.4:7420"), entry("b", "http://100.71.3.90:7420")];
  const left = removePaired(list, "a");
  assert.deepEqual(left, [list[1]]);
  savePaired(s, left);
  assert.ok(!s.data.get("hydro.machines")!.includes("key-a"));
  assert.deepEqual(removePaired(list, "zzz"), list);
});

test("a paired machine is online when its /api/machine answers its key, revoked on 401/403, else offline", async () => {
  const seen: { url: string; init: RequestInit }[] = [];
  const info = { name: "home-server", os: "linux", version: "0.9.0", url: "http://100.88.12.4:7420" };
  const ok = async (url: string, init: RequestInit) => {
    seen.push({ url, init });
    return new Response(JSON.stringify(info), { status: 200 });
  };
  const e = entry("a", "http://100.88.12.4:7420", "k-secret");
  assert.deepEqual(await probeMachine(ok as typeof fetch, e), { state: "online", info });
  assert.equal(seen[0].url, "http://100.88.12.4:7420/api/machine");
  assert.equal(seen[0].url.includes("k-secret"), false);
  assert.deepEqual(seen[0].init.headers, { Authorization: "Bearer k-secret" });
  assert.equal(seen[0].init.credentials, "omit");
  const status = (code: number) => (async () => new Response("{}", { status: code })) as typeof fetch;
  assert.deepEqual(await probeMachine(status(401), e), { state: "revoked", info: null });
  assert.deepEqual(await probeMachine(status(403), e), { state: "revoked", info: null });
  assert.deepEqual(await probeMachine(status(500), e), { state: "offline", info: null });
  const down = (async () => {
    throw new TypeError("Failed to fetch");
  }) as typeof fetch;
  assert.deepEqual(await probeMachine(down, e), { state: "offline", info: null });
});

test("a paired machine's card: its saved name until it answers, then what it reports", () => {
  const e = entry("a", "http://100.88.12.4:7420");
  assert.deepEqual(pairedMachine(e, null), { id: "a", name: "a", os: null, version: null, url: e.url, current: false });
  const m = pairedMachine(e, { name: "home-server", os: "linux", version: "0.9.0", url: e.url });
  assert.deepEqual(m, { id: "a", name: "home-server", os: "Linux", version: "0.9.0", url: e.url, current: false });
  assert.equal(machineDetail(m), "Linux · 100.88.12.4");
  assert.equal(machineIcon(m), "i-cpu");
  assert.deepEqual(machineState("online"), { text: "En línea", dot: "done" });
  assert.deepEqual(machineState("offline"), { text: "Sin conexión", dot: "off" });
  assert.deepEqual(machineState("revoked"), { text: "Clave revocada", dot: "error" });
  assert.deepEqual(machineState("checking"), { text: "Comprobando…", dot: "off" });
});

test("the OS hydrod reports reads as a product name", () => {
  const me = (os: string) => currentMachine({ name: "fl-pc", os, version: "0.9.0", url: loc.origin }, loc).os;
  assert.equal(me("windows"), "Windows");
  assert.equal(me("macos"), "macOS");
  assert.equal(me("linux"), "Linux");
  assert.equal(me("Windows 11"), "Windows 11");
});

// ── the desktop machine switcher (hydro-floating S7, artboards 12-13) ────────────────────────────────────────────

test("each machine's key is the one its pairing kept; this machine has none of its own here", () => {
  const entries = [entry("laptop", "http://100.84.12.7:7420")];
  assert.equal(keyForMachine(entries, "laptop"), "key-laptop");
  assert.equal(keyForMachine(entries, CURRENT), null, "the serving machine's token is kept apart");
  assert.equal(keyForMachine(entries, "gone"), null);
});

test("the switcher lists this machine and the linked ones with their state and waiting agents", () => {
  const me = currentMachine({ name: "estudio-pc", os: "windows", version: "0.9.0", url: loc.origin }, loc);
  const list = machineList(me, [paired("laptop", "http://100.84.12.7:7420"), paired("server", "http://100.77.30.9:7420")]);
  const rows = switchRows(list, { server: { state: "revoked", spaces: null } }, CURRENT, true, [space("a", con("1", "waiting"), con("2", "working"))]);
  assert.deepEqual(rows.map((r) => [r.machine.id, r.state, r.waiting, r.active]), [
    [CURRENT, "online", 1, true],
    ["laptop", "checking", 0, false],
    ["server", "revoked", 0, false],
  ]);
  assert.equal(machineDetail(rows[0].machine), "Windows · 100.125.66.87", "the row reads its machine");
  assert.equal(machineIcon(rows[1].machine), "i-cpu");

  const offline = switchRows(list, {}, CURRENT, false, []);
  assert.equal(offline[0].state, "offline", "this machine says so when its last request did not arrive");
  const linked = switchRows(list, { laptop: { state: "online", spaces: [space("b", con("3", "waiting")), space("c", con("4", "waiting"))] } }, "laptop", true, []);
  assert.deepEqual([linked[1].state, linked[1].waiting, linked[1].active], ["online", 2, true]);
});

// ── a notification opens on its own machine (hydro-floating S7) ────────────────────────────────────────────────

test("a notification's console opens only on the machine on screen, once that machine lists it", () => {
  const list = [space("s", con("c1")), space("t", con("c2"))];
  assert.equal(landedSpace({ machine: CURRENT, id: "c2" }, CURRENT, list)?.id, "t", "the console's own space comes back");
  assert.equal(landedSpace({ machine: "d1", id: "c1" }, CURRENT, list), null, "another machine's console never opens here");
  assert.equal(landedSpace({ machine: "d1", id: "c1" }, "d1", [space("t", con("c2"))]), null, "and not before that machine lists it");
  assert.equal(landedSpace({ machine: CURRENT, id: "gone" }, CURRENT, list), null);
  assert.equal(landedSpace(null, CURRENT, list), null);
});

test("a device key reaches its own machine and this machine's token keeps its origin", async () => {
  // api.ts reads the page's location and keeps one origin per key; node has no page, so the test lends it one.
  (globalThis as unknown as { location: URL }).location = new URL("http://127.0.0.1:7420/");
  useOrigin("K", "http://pc2:7420");
  assert.equal(remote("K"), "http://pc2:7420");
  assert.equal(remote("owner-token"), "", "the serving machine's token has no origin of its own");
  assert.equal(credentials("K"), "omit");
  assert.equal(credentials("owner-token"), "same-origin");
  assert.equal(eventsSocketUrl("K"), "ws://pc2:7420/api/events?token=K");
  assert.equal(eventsSocketUrl("owner-token"), "ws://127.0.0.1:7420/api/events?token=owner-token");
  assert.equal(keyForMachine([{ url: "http://pc2:7420", device_id: "d1", key: "K", name: "pc2" }], CURRENT), null);

  // What the requests themselves do: one origin per key, Bearer header and no cookies on the linked machine.
  const urls: string[] = [];
  const modes: RequestCredentials[] = [];
  const real = globalThis.fetch;
  globalThis.fetch = (async (input: unknown, init: RequestInit) => {
    urls.push(String(input));
    modes.push(init.credentials as RequestCredentials);
    return new Response("[]", { status: 200, headers: { "Content-Type": "application/json" } });
  }) as typeof fetch;
  try {
    await api("owner-token", "GET", "/spaces");
    await api("K", "GET", "/spaces");
  } finally {
    globalThis.fetch = real;
  }
  assert.deepEqual(urls, ["/api/spaces", "http://pc2:7420/api/spaces"], "this machine same-origin, the linked one by its own URL");
  assert.deepEqual(modes, ["same-origin", "omit"]);
});
