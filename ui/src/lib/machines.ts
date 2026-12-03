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

/**
 * This machine first, then paired ones in their order; a paired entry for this machine's address is dropped. The
 * Android app serves no machine (`current` null): only the paired ones.
 */
export function machineList(current: Machine | null, paired: readonly Machine[] = []): Machine[] {
  return current ? [current, ...paired.filter((m) => m.url !== current.url && m.id !== current.id)] : [...paired];
}

/** Every agent on the machine, the ones waiting for you first. */
export function machineAgents(spaces: readonly Space[]): AgentRef[] {
  const all = spaces.flatMap((space) => space.consoles.flatMap((c) => (c.agent ? [{ space, console: c, agent: c.agent }] : [])));
  return [...all.filter((a) => a.agent.state === "waiting"), ...all.filter((a) => a.agent.state !== "waiting")];
}

const needYou = (n: number) => `${n} te necesita${n === 1 ? "" : "n"}`;

/** The status chip of a machine card. */
export function machineStatus(spaces: readonly Space[]): { tone: "waiting" | "working"; text: string } | null {
  const agents = machineAgents(spaces);
  const waiting = agents.filter((a) => a.agent.state === "waiting").length;
  if (waiting) return { tone: "waiting", text: needYou(waiting) };
  // Starting and idle agents are not working.
  const working = agents.filter((a) => a.agent.state === "working").length;
  return working ? { tone: "working", text: `${working} trabajando` } : null;
}

export function homeSubtitle(machines: number, waiting: number): string {
  const count = `${machines} equipo${machines === 1 ? "" : "s"}`;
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

export function machineState(state: MachineState): { text: string; dot: "done" | "off" | "error" } {
  if (state === "online") return { text: "En línea", dot: "done" };
  if (state === "revoked") return { text: "Clave revocada", dot: "error" };
  return { text: state === "checking" ? "Comprobando…" : "Sin conexión", dot: "off" };
}

/** The key of a linked machine; `CURRENT` has none here (its owner token is kept separately) and an unknown one null. */
export function keyForMachine(paired: readonly PairedEntry[], id: string): string | null {
  if (id === CURRENT) return null;
  const hit = paired.find((e) => e.device_id === id);
  if (!hit) return null;
  const { key } = hit;
  return key;
}

/** The space holding a notification's console, once the machine on screen is that console's machine and lists it; else
 *  null (a toast's "Abrir", `#console=<id>`). */
export function landedSpace(pending: { machine: string; id: string } | null, active: string, spaces: readonly Space[]): Space | null {
  if (!pending || pending.machine !== active) return null;
  return spaces.find((s) => s.consoles.some((c) => c.id === pending.id)) ?? null;
}
