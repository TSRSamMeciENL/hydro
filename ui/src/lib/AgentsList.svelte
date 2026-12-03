<script lang="ts">
  import type { Space } from "./api";
  import { agentSections, byProject } from "./agents";
  import { agentLook } from "./agentState";
  import { elapsedShort } from "./sidebar";
  import { wslDistro } from "./wsl";
  import { machineAgents, machineState, type Machine, type MachineState } from "./machines";
  import AgentIcon from "./AgentIcon.svelte";

  /** Phone (hydro-floating S1, artboard design/hydro-floating/08 screen 5): every linked machine under an uppercase
   * section label, then one floating card per agent — its project and console, what it is doing and its state chip; a
   * tap opens that machine's console. A machine that does not answer says so instead of showing zero. */
  let {
    machines,
    spaces,
    probes,
    now,
    onopen,
  }: {
    machines: Machine[];
    /** This machine's spaces (the browser; the app has no such machine); null while not loaded (a linked machine's
     * screens). */
    spaces: Space[] | null;
    /** What each linked machine's probe and events say, its spaces while online. */
    probes: Record<string, { state?: MachineState; spaces: Space[] | null } | undefined>;
    now: number;
    onopen: (machine: string, consoleId: string) => void;
  } = $props();

  let sections = $derived(agentSections(machines, spaces, probes, machineAgents));
  let none = $derived(sections.every((s) => !s.agents.length));
</script>

<div class="agents">
  {#each sections as g (g.machine.id)}
    {@const look = machineState(g.state)}
    <div class="sec">
      <span class="dot {look.dot}" class:off={look.dot === "off"}></span><span class="mn">{g.machine.name}</span>
      <span class="n">{g.state === "online" ? g.agents.length : `${look.text.toLowerCase()} · agentes desconocidos`}</span>
    </div>
    {#each byProject(g.agents) as p (p.space.id)}
      {#each p.agents as a (a.console.id)}
        {@const ago = a.agent.activity ? elapsedShort(a.agent.activity.since, now) : ""}
        <button class="card" onclick={() => onopen(g.machine.id, a.console.id)}>
          <AgentIcon kind={a.agent.kind} label={a.agent.label} state={a.agent.state} size={24} />
          <span class="tx">
            <span class="l1" title={p.space.cwd}>{p.space.name}{#if p.space.wsl || wslDistro(p.space.cwd)}<span class="wsl">WSL</span>{/if}<span class="sub"> · {a.console.name?.trim() || a.console.title}</span></span>
            <span class="l2">{a.agent.activity ? `${a.agent.activity.text}${ago ? ` · ${ago}` : ""}` : agentLook(a.agent.state).words}</span>
            <span class="chip status {a.agent.state}"><span class="dot {a.agent.state}"></span>{agentLook(a.agent.state).label}</span>
          </span>
        </button>
      {/each}
    {/each}
  {/each}
  {#if none}
    <p class="hint">Los agentes que inicies en una consola de Hydro (gentle-shell, claude, codex…) en cualquier equipo vinculado aparecen aquí.</p>
  {/if}
</div>

<style>
  .agents { height: 100%; overflow: auto; padding: 4px 12px 24px; box-sizing: border-box; display: flex; flex-direction: column; gap: 8px; }
  /* Machine heading (artboard 08 `.sec`): uppercase, dim, its state dot and the count at the right. */
  .sec { display: flex; align-items: center; gap: 6px; height: 28px; margin-top: 6px; padding: 0 4px; font-size: 10.5px; font-weight: 600; letter-spacing: 0.06em; text-transform: uppercase; color: var(--outline); }
  .sec:first-child { margin-top: 0; }
  .sec .mn { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sec .n { flex: none; font-family: var(--mono); letter-spacing: 0; text-transform: none; }
  .dot.off { background: var(--outline); }
  /* A floating card (artboard 08 `.pcard`), the agent's icon at its left. */
  .card { width: 100%; display: flex; align-items: flex-start; gap: 12px; padding: 12px; border-radius: var(--r-md); border: 1px solid var(--panel-line); background: var(--panel-bg); text-align: left; }
  .card .tx { flex: 1; min-width: 0; display: flex; flex-direction: column; align-items: flex-start; }
  .l1 { display: flex; align-items: center; gap: 4px; max-width: 100%; font-size: 14px; line-height: 19px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .l1 .sub { font: 400 11.5px var(--font); color: var(--outline); overflow: hidden; text-overflow: ellipsis; }
  .l2 { margin-top: 2px; font-size: 12px; line-height: 17px; color: var(--outline); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; max-width: 100%; }
  .wsl { flex: none; padding: 0 4px; border-radius: var(--r-xs); background: var(--secondary-container); color: var(--on-secondary-container); font: 600 10px/14px var(--mono); letter-spacing: 0.04em; }
  .card .chip { margin-top: 8px; }
  .hint { margin: 4px; font-size: 12px; line-height: 1.4; color: var(--on-surface-variant); }
</style>
