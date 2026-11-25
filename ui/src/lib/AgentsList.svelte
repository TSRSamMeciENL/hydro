<script lang="ts">
  import type { Space } from "./api";
  import { agentsByMachine, byProject } from "./agents";
  import { agentLook } from "./agentState";
  import { activityLine } from "./events";
  import { machineAgents, type Machine } from "./machines";
  import AgentIcon from "./AgentIcon.svelte";

  /** Phone: the agents of every machine, grouped by machine; a tap opens that machine's console. */
  let {
    machines,
    spaces,
    probes,
    now,
    onopen,
  }: {
    machines: Machine[];
    /** This machine's spaces (the browser); the app has no such machine. */
    spaces: Space[];
    /** What each linked machine's probe and events say, its spaces while online. */
    probes: Record<string, { spaces: Space[] | null } | undefined>;
    now: number;
    onopen: (machine: string, consoleId: string) => void;
  } = $props();

  let groups = $derived(agentsByMachine(machines, spaces, probes, machineAgents));
</script>

<div class="agents">
  {#each groups as g (g.machine.id)}
    <div class="ph label-s">{g.machine.name.toUpperCase()} · {g.agents.length}</div>
    {#each byProject(g.agents) as p (p.space.id)}
      <div class="pj label-s">{p.space.name}</div>
      {#each p.agents as a (a.console.id)}
        <button class="nav-item compact" onclick={() => onopen(g.machine.id, a.console.id)}>
          <AgentIcon kind={a.agent.kind} label={a.agent.label} state={a.agent.state} size={24} />
          <span class="text"><b>{a.agent.label}</b><span>{a.agent.activity ? activityLine(a.agent.activity, now) : a.console.title}</span></span>
          <span class="chip status {a.agent.state}"><span class="dot {a.agent.state}"></span>{agentLook(a.agent.state).label}</span>
        </button>
      {/each}
    {/each}
  {:else}
    <div class="ph label-s">AGENTS</div>
    <p class="hint">Agents you start in a Hydro console (gentle-shell, claude, codex…) on any linked machine show up here.</p>
  {/each}
</div>

<style>
  .agents { height: 100%; overflow: auto; padding: 0 16px 24px; box-sizing: border-box; }
  .ph { color: var(--on-surface-variant); margin: 14px 4px 8px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .pj { color: var(--on-surface); margin: 8px 4px 4px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .hint { margin: 8px 4px; font-size: 12px; color: var(--on-surface-variant); line-height: 1.4; }
</style>
