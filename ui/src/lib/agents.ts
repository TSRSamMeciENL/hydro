// The phone's Agents tab (design/hydro-material/03-mobile.html): the agents of every machine, this one and the
// linked ones, from the spaces their probes and events keep; loaded with the tab.
import type { Space } from "./api";
import type { AgentRef, Machine, MachineState } from "./machines";

export interface MachineAgents {
  machine: Machine;
  agents: AgentRef[];
}

/**
 * Each machine with agents, in machine order, as `agentsOf` (machines.ts `machineAgents`) orders them. This machine
 * uses `current`; a linked one its probe's spaces (null while offline or revoked), so it shows even if never opened.
 */
export function agentsByMachine(
  machines: readonly Machine[],
  current: readonly Space[],
  probes: Readonly<Record<string, { spaces: Space[] | null } | undefined>>,
  agentsOf: (spaces: readonly Space[]) => AgentRef[],
): MachineAgents[] {
  return machines.flatMap((machine) => {
    const agents = agentsOf(machine.current ? current : (probes[machine.id]?.spaces ?? []));
    return agents.length ? [{ machine, agents }] : [];
  });
}

/** A machine's agents grouped by project, in the order each project first appears (so one with an agent waiting for you leads). */
export function byProject(agents: readonly AgentRef[]): { space: Space; agents: AgentRef[] }[] {
  const groups = new Map<string, { space: Space; agents: AgentRef[] }>();
  for (const a of agents) {
    const g = groups.get(a.space.id);
    if (g) g.agents.push(a);
    else groups.set(a.space.id, { space: a.space, agents: [a] });
  }
  return [...groups.values()];
}

/** Every agent waiting for you on every machine, in machine order (the phone's "Needs you" card, artboard 03 screen 1).
 * `current` is null while this machine's spaces are not loaded (on a linked machine's screens). */
export function waitingAcross(
  machines: readonly Machine[],
  current: readonly Space[] | null,
  probes: Readonly<Record<string, { spaces: Space[] | null } | undefined>>,
  agentsOf: (spaces: readonly Space[]) => AgentRef[],
): { machine: Machine; ref: AgentRef }[] {
  return agentsByMachine(machines, current ?? [], probes, agentsOf).flatMap((g) =>
    g.agents.filter((a) => a.agent.state === "waiting").map((ref) => ({ machine: g.machine, ref })),
  );
}

export interface MachineSection {
  machine: Machine;
  state: MachineState;
  agents: AgentRef[];
}

/** The Agents tab (screen 5): every machine with how it answered and, when online, its agents; an offline, revoked or
 * not yet probed machine has none listed, so it can say so instead of showing zero. This machine is online, or not
 * known yet when `current` is null (its spaces are not loaded on a linked machine's screens). */
export function agentSections(
  machines: readonly Machine[],
  current: readonly Space[] | null,
  probes: Readonly<Record<string, { state?: MachineState; spaces: Space[] | null } | undefined>>,
  agentsOf: (spaces: readonly Space[]) => AgentRef[],
): MachineSection[] {
  return machines.map((machine) => {
    const p = probes[machine.id];
    const state: MachineState = machine.current ? (current ? "online" : "checking") : (p?.state ?? "checking");
    const spaces = machine.current ? (current ?? []) : (p?.spaces ?? []);
    return { machine, state, agents: state === "online" ? agentsOf(spaces) : [] };
  });
}
