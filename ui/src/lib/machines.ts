// The machines the phone can reach (design/hydro-material/03-mobile.html). For now only the one serving the UI;
// paired machines join the same list later.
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

/** Id of the machine serving the UI, whatever address it was opened with. */
export const CURRENT = "local";

/** This machine as hydrod describes it, else named after the host the page came from. */
export function currentMachine(info: MachineInfo | null, loc: { hostname: string; origin: string }): Machine {
  return {
    id: CURRENT,
    name: info?.name || loc.hostname,
    os: info?.os || null,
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
  return agents.length ? { tone: "working", text: `${agents.length} working` } : null;
}

export function homeSubtitle(machines: number, waiting: number): string {
  const count = `${machines} machine${machines === 1 ? "" : "s"}`;
  return waiting ? `${count} · ${needYou(waiting)}` : count;
}
