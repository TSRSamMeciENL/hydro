// The machines the phone can reach (design/hydro-material/03-mobile.html): the one serving the UI, then the ones
// linked with a pairing code, each with its own device key kept only in this browser's localStorage.
import type { AgentInfo, Console, Space } from "./api";

/** What `GET /api/machine` reports about the machine running hydrod. */
export interface MachineInfo {
  name: string;
  os: string;
  version: string;
  url: string;
}

export interface Machine {
  id: string;
  name: string;
  os: string | null;
  version: string | null;
  url: string;
  /** The machine this UI is served from. */
  current: boolean;
}

export interface AgentRef {
  space: Space;
  console: Console;
  agent: AgentInfo;
}

/** A machine this phone linked to: where it is, and the key it gave this phone. */
export interface PairedEntry {
  url: string;
  device_id: string;
  key: string;
  name: string;
}

/** What a paired machine's `/api/machine` said last: reachable, unreachable, or its key no longer works. */
export type MachineState = "checking" | "online" | "offline" | "revoked";

/** Id of the machine serving the UI, whatever address it was opened with. */
export const CURRENT = "local";
const KEY = "hydro.machines";
const OS_NAMES: Record<string, string> = { windows: "Windows", macos: "macOS", linux: "Linux", freebsd: "FreeBSD" };
/** "Windows" for hydrod's `windows`; anything already readable stays. */
const osName = (os: string | undefined) => (os ? (OS_NAMES[os] ?? os) : null);

/** This machine as hydrod describes it, else named after the host the page came from. */
export function currentMachine(info: MachineInfo | null, loc: { hostname: string; origin: string }): Machine {
  return {
    id: CURRENT,
    name: info?.name || loc.hostname,
    os: osName(info?.os),
    version: info?.version || null,
    url: info?.url || loc.origin,
    current: true,
  };
}

/** This machine first, then paired ones in their order; a paired entry for this machine's address is dropped. */
export function machineList(current: Machine, paired: readonly Machine[] = []): Machine[] {
  return [current, ...paired.filter((m) => m.url !== current.url && m.id !== current.id)];
}

/** "Windows 11 · 100.125.66.87": the OS when known and the address. */
export function machineDetail(m: Machine): string {
  let host = m.url;
  try {
    host = new URL(m.url).hostname;
  } catch {}
  return [m.os, host].filter(Boolean).join(" · ");
}

/** Linux boxes look like servers in artboard 03; everything else gets the terminal. */
export function machineIcon(m: Machine): string {
  return /linux|ubuntu|debian|fedora|arch|alpine/i.test(m.os ?? "") ? "i-cpu" : "i-terminal";
}

/** Every agent on the machine, the ones waiting for you first. */
export function machineAgents(spaces: readonly Space[]): AgentRef[] {
  const all = spaces.flatMap((space) => space.consoles.flatMap((c) => (c.agent ? [{ space, console: c, agent: c.agent }] : [])));
  return [...all.filter((a) => a.agent.state === "waiting"), ...all.filter((a) => a.agent.state !== "waiting")];
}

const needYou = (n: number) => `${n} need${n === 1 ? "s" : ""} you`;

/** The status chip of a machine card. */
export function machineStatus(spaces: readonly Space[]): { tone: "waiting" | "working"; text: string } | null {
  const agents = machineAgents(spaces);
  const waiting = agents.filter((a) => a.agent.state === "waiting").length;
  if (waiting) return { tone: "waiting", text: needYou(waiting) };
  // Starting and idle agents are not working.
  const working = agents.filter((a) => a.agent.state === "working").length;
  return working ? { tone: "working", text: `${working} working` } : null;
}

export function homeSubtitle(machines: number, waiting: number): string {
  const count = `${machines} machine${machines === 1 ? "" : "s"}`;
  return waiting ? `${count} · ${needYou(waiting)}` : count;
}
/** A paired machine's card: the name saved when linking until the machine answers, then what it reports. */
export function pairedMachine(entry: PairedEntry, info: MachineInfo | null): Machine {
  return { id: entry.device_id, name: info?.name || entry.name, os: osName(info?.os), version: info?.version || null, url: entry.url, current: false };
}

const isEntry = (v: unknown): v is PairedEntry =>
  !!v && typeof v === "object" && (["url", "device_id", "key", "name"] as const).every((k) => typeof (v as Record<string, unknown>)[k] === "string");

export function loadPaired(store: Pick<Storage, "getItem">): PairedEntry[] {
  try {
    const list: unknown = JSON.parse(store.getItem(KEY) ?? "[]");
    return Array.isArray(list) ? list.filter(isEntry).map(({ url, device_id, key, name }) => ({ url, device_id, key, name })) : [];
  } catch {
    return [];
  }
}

export function savePaired(store: Pick<Storage, "setItem">, list: readonly PairedEntry[]): void {
  store.setItem(KEY, JSON.stringify(list));
}

/** Adds a linked machine; linking the same address again replaces its old entry (and key) in place. */
export function addPaired(list: readonly PairedEntry[], entry: PairedEntry): PairedEntry[] {
  const at = list.findIndex((e) => e.url === entry.url);
  return at < 0 ? [...list, entry] : list.map((e, i) => (i === at ? entry : e));
}

/** Forgets a machine and its key. */
export function removePaired(list: readonly PairedEntry[], id: string): PairedEntry[] {
  return list.filter((e) => e.device_id !== id);
}

/** Asks a paired machine about itself with its own key (Bearer header, never in the URL, no cookies). */
export async function probeMachine(fetcher: typeof fetch, entry: PairedEntry): Promise<{ state: MachineState; info: MachineInfo | null }> {
  try {
    const res = await fetcher(`${entry.url}/api/machine`, { headers: { Authorization: `Bearer ${entry.key}` }, credentials: "omit" });
    if (res.status === 401 || res.status === 403) return { state: "revoked", info: null };
    if (!res.ok) return { state: "offline", info: null };
    return { state: "online", info: (await res.json()) as MachineInfo };
  } catch {
    return { state: "offline", info: null };
  }
}

export function machineState(state: MachineState): { text: string; dot: "done" | "off" | "error" } {
  if (state === "online") return { text: "Online", dot: "done" };
  if (state === "revoked") return { text: "Key revoked", dot: "error" };
  return { text: state === "checking" ? "Checking…" : "Offline", dot: "off" };
}
