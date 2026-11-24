// The phone's Agents tab (design/hydro-material/03-mobile.html): the agents of every machine, this one and the
// linked ones, from the spaces their probes and events keep; loaded with the tab.
import type { Space } from "./api";
import type { AgentRef, Machine } from "./machines";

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
