<script lang="ts">
  import type { Space } from "./api";
  import { agentSections, byProject } from "./agents";
  import { agentLook } from "./agentState";
  import { elapsedShort } from "./sidebar";
  import { wslDistro } from "./wsl";
  import { machineAgents, machineState, type Machine, type MachineState } from "./machines";
  import AgentIcon from "./AgentIcon.svelte";

  /** Phone (artboard design/hydro-compact/03 screen 5): every linked machine, then its projects and their agents; a tap
   * opens that machine's console. A machine that does not answer says so instead of showing zero. */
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
    <div class="ph label-s">
      <span class="dot {look.dot}"></span><span class="mn">{g.machine.name}</span>
      <span class="n">{g.state === "online" ? g.agents.length : `${look.text.toLowerCase()} · agents unknown`}</span>
    </div>
    {#each byProject(g.agents) as p (p.space.id)}
      <div class="pj" title={p.space.cwd}>{p.space.name}{#if p.space.wsl || wslDistro(p.space.cwd)}<span class="wsl">WSL</span>{/if}</div>
      {#each p.agents as a (a.console.id)}
        {@const ago = a.agent.activity ? elapsedShort(a.agent.activity.since, now) : ""}
        <button class="nav-item compact" onclick={() => onopen(g.machine.id, a.console.id)}>
          <AgentIcon kind={a.agent.kind} label={a.agent.label} state={a.agent.state} size={24} />
          <span class="text">
            <b>{a.agent.label} <span class="sub">{a.console.name?.trim() || a.console.title}</span></b>
            <span>{a.agent.activity ? `${a.agent.activity.text}${ago ? ` · ${ago}` : ""}` : agentLook(a.agent.state).words}</span>
          </span>
          <span class="chip status {a.agent.state}"><span class="dot {a.agent.state}"></span>{agentLook(a.agent.state).label}</span>
        </button>
      {/each}
    {/each}
  {/each}
  {#if none}
    <p class="hint">Agents you start in a Hydro console (gentle-shell, claude, codex…) on any linked machine show up here.</p>
  {/if}
</div>

<style>
  .agents { height: 100%; overflow: auto; padding: 0 0 24px; box-sizing: border-box; }
  /* Machine heading: monospace caps, --outline (5.84:1 on --surface), its state dot and the count at the right. */
  .ph { display: flex; align-items: center; gap: 6px; height: 32px; margin: 6px 0 0; padding: 0 16px; font: 600 11px/14px var(--mono); letter-spacing: 0.08em; color: var(--outline); text-transform: uppercase; }
  .ph:first-child { margin-top: 0; }
  .ph .mn { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ph .n { flex: none; font-weight: 500; letter-spacing: 0; text-transform: none; }
  .dot.off { background: var(--outline); }
  /* Project subheading: 24 px, plain text in --on-surface-variant. */
  .pj { display: flex; align-items: center; gap: 6px; height: 24px; padding: 0 16px; font-size: 11.5px; line-height: 16px; color: var(--on-surface-variant); overflow: hidden; white-space: nowrap; }
  .wsl { flex: none; padding: 0 4px; border-radius: var(--r-xs); background: var(--surface-highest); color: var(--on-surface-variant); font: 600 10px/14px var(--font); letter-spacing: 0.04em; }
  /* A 52 px full-width row over a 1 px divider; a waiting one is tinted (app.css .nav-item). */
  .nav-item { min-height: var(--p-row); gap: 12px; padding: 6px 12px 6px 16px; border-radius: 0; border-bottom: 1px solid var(--surface-container); }
  .nav-item .text b { font-size: 14px; line-height: 19px; }
  .nav-item .text b .sub { font: 400 11.5px var(--mono); color: var(--outline); }
  .nav-item .text > span { font-size: 12px; line-height: 16px; }
  .hint { margin: 4px 16px; font-size: 12px; color: var(--on-surface-variant); line-height: 1.4; }
</style>
