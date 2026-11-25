<script lang="ts">
  // The desktop drawer's body (spaces, agents, Processes and Settings), loaded right after the shell paints: the
  // drawer itself stays in App.svelte, so its width and background are there from the first frame.
  import type { AgentInfo, Space } from "./api";
  import type { AgentRef } from "./machines";
  import { byProject } from "./agents";
  import { agentLook } from "./agentState";
  import Icon from "./Icon.svelte";
  import AgentIcon from "./AgentIcon.svelte";

  let {
    spaces,
    agents,
    activeSpaceId,
    activeConsoleId,
    page,
    settingsOpen,
    owner,
    error,
    now,
    hooks,
    tip,
    oncreate,
    onselect,
    ondelete,
    onopen,
    onprocesses,
    onsettings,
  }: {
    spaces: Space[];
    agents: AgentRef[];
    activeSpaceId: string | null;
    activeConsoleId: string | null;
    page: "console" | "processes";
    settingsOpen: boolean;
    owner: boolean;
    error: string | null;
    now: number;
    hooks: typeof import("./hooks") | null;
    tip: (a: AgentInfo, now: number, id: string) => string;
    oncreate: () => void;
    onselect: (id: string) => void;
    ondelete: (space: Space) => void;
    onopen: (spaceId: string, consoleId: string) => void;
    onprocesses: () => void;
    onsettings: () => void;
  } = $props();

  const agentsOf = (s: Space) => s.consoles.filter((c) => c.agent);
  const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;
</script>

<div class="brand">
  <span class="logo"><Icon name="i-hydro" size={18} /></span>
  <span class="title-m">Hydro</span>
  <span class="conn" title={error ? `Error: ${error}` : "Connected"}><span class="dot {error ? 'error' : 'done'}"></span>{location.hostname}</span>
</div>
<button class="btn tonal new" onclick={oncreate}>
  <Icon name="i-add" size={18} />Open project
</button>
<div class="section label-s on-variant">SPACES</div>
<ul class="spaces">
  {#each spaces as space (space.id)}
    <li>
      <button class="nav-item" class:active={space.id === activeSpaceId && page === "console"} onclick={() => onselect(space.id)} title={space.cwd}>
        <Icon name="f-git" size={24} />
        <span class="text"><b>{space.name}</b><span>{plural(space.consoles.length, "console")}</span></span>
        <span class="stack">
          {#each agentsOf(space) as c (c.id)}<AgentIcon kind={c.agent!.kind} label={c.agent!.label} state={c.agent!.state} />{/each}
        </span>
      </button>
      <button class="icon-btn sm del" title="Delete space" aria-label="Delete space {space.name}" onclick={() => ondelete(space)}><Icon name="i-close" size={16} /></button>
    </li>
  {:else}
    <li class="empty">No spaces yet. Open a project folder to start.</li>
  {/each}
</ul>
<div class="divider"></div>
<div class="section label-s on-variant">AGENTS{agents.length ? ` · ${agents.length}` : ""}</div>
<div class="agents">
  {#each byProject(agents) as p (p.space.id)}
    <div class="pj label-s">{p.space.name}</div>
    {#each p.agents as a (a.console.id)}
    <button
      class="nav-item compact"
      class:active={a.console.id === activeConsoleId && page === "console"}
      onclick={() => onopen(a.space.id, a.console.id)}
      title="{tip(a.agent, now, a.console.id)}
{a.space.name} / {a.console.title}"
    >
      <AgentIcon kind={a.agent.kind} label={a.agent.label} state={a.agent.state} size={24} />
      <span class="text" class:nohooks={hooks?.silent(a.agent, a.console.id, now)}><b>{a.agent.label}</b><span>{a.agent.activity?.text ?? a.console.title}</span></span>
      <span class="chip status {a.agent.state}"><span class="dot {a.agent.state}"></span>{agentLook(a.agent.state).label}</span>
    </button>
    {/each}
  {:else}
    <p class="hint">Agents you start in a Hydro console (gentle-shell, claude, codex…) show up here.</p>
  {/each}
</div>
<div class="bottom">
  <div class="divider"></div>
  <button class="nav-item compact" class:active={page === "processes"} onclick={onprocesses}>
    <Icon name="i-cpu" />
    <span class="text"><b>Processes</b><span>{plural(spaces.reduce((n, s) => n + s.consoles.length, 0), "console")}</span></span>
  </button>
  <button class="nav-item compact" class:active={settingsOpen} onclick={onsettings}>
    <Icon name="i-tune" />
    <span class="text"><b>Settings</b><span>{owner ? "Panels, connection, devices" : "Panels, connection"}</span></span>
  </button>
</div>

<style>
  .logo { width: 20px; height: 20px; border-radius: 5px; background: linear-gradient(135deg, var(--primary-container), var(--on-primary)); color: var(--on-primary-container); display: grid; place-items: center; flex: none; }
  .logo :global(svg) { width: 14px; height: 14px; }
  .brand { display: flex; align-items: center; gap: 8px; height: var(--strip); padding: 0 10px; border-bottom: var(--hair); flex: none; }
  .brand .title-m { font-size: 13px; line-height: 16px; }
  /* The desktop app's title bar carries the brand. */
  :global(.chrome) .brand { display: none; }
  .conn { margin-left: auto; display: inline-flex; align-items: center; gap: 5px; font: 11px/14px var(--mono); color: var(--outline); min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .btn.new { margin: 8px 6px 2px; flex: none; height: var(--row); padding: 0 10px; border-radius: var(--r-xs); background: transparent; border: 1px solid var(--outline); color: var(--primary); font-size: 12px; }
  .btn.new :global(svg) { width: 14px; height: 14px; }
  /* Section labels: monospace caps, --outline (5.41:1 on the sidebar). */
  .section { display: flex; align-items: center; height: 24px; margin-top: 6px; padding: 0 6px 0 12px; font: 600 11px/14px var(--mono); letter-spacing: 0.08em; color: var(--outline); flex: none; }
  .spaces { list-style: none; margin: 0; padding: 0 6px; overflow: auto; min-height: var(--row); flex-shrink: 1; }
  .spaces li { position: relative; }
  .spaces li.empty { color: var(--on-surface-variant); padding: 4px 6px; font-size: 12px; line-height: 17px; }
  .nav-item.active::before { left: -6px; }
  .spaces .nav-item > :global(svg), .bottom .nav-item > :global(svg) { width: 16px; height: 16px; }
  .bottom .nav-item > :global(svg) { color: var(--on-surface-variant); }
  /* One line per project and for Processes/Settings: the name, then its count in the monospace meta style. */
  .spaces .text, .bottom .text { flex-direction: row; align-items: baseline; gap: 8px; }
  .spaces .text b { flex: 1; min-width: 0; }
  .spaces .text span, .bottom .text span { flex: none; font-family: var(--mono); }
  .bottom .text b { flex: none; }
  .bottom .text span { flex: 1; min-width: 0; text-align: right; }
  .spaces .del { position: absolute; right: 4px; top: 50%; translate: 0 -50%; width: 20px; height: 20px; opacity: 0; }
  .spaces .del :global(svg) { width: 14px; height: 14px; }
  .spaces li:hover .del, .spaces .del:focus-visible { opacity: 1; }
  .spaces li:hover .stack { visibility: hidden; }
  .stack { display: flex; gap: 6px; padding-right: 2px; }
  .stack :global(svg) { width: 14px; height: 14px; }
  .divider { height: 1px; background: var(--outline-variant); margin: 6px 12px; flex: none; }
  .agents { overflow: auto; min-height: 0; flex-shrink: 1; padding: 0 6px; }
  .agents .pj { padding: 4px 6px 2px 8px; font: 11px/14px var(--mono); letter-spacing: 0; color: var(--on-surface-variant); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  /* An agent row (40 px): icon, name and state (dot + text, no chip) on the first line, its activity below. */
  .agents .nav-item { display: grid; grid-template-columns: 16px minmax(0, 1fr) auto; grid-template-rows: 16px 14px; column-gap: 8px; align-items: center; padding: 4px 8px; }
  .agents .nav-item > :global(.agent-ring) { grid-row: 1 / 3; }
  .agents .nav-item :global(.agent-ring svg) { width: 16px; height: 16px; }
  .agents .text { display: contents; }
  .agents .text b { grid-column: 2; grid-row: 1; }
  .agents .text span { grid-column: 2 / 4; grid-row: 2; }
  .agents .chip.status { grid-column: 3; grid-row: 1; height: 16px; padding: 0; background: transparent; }
  .agents .chip.status.waiting { color: var(--waiting); }
  .agents .chip.status.idle, .agents .chip.status.starting { color: var(--on-surface-variant); }
  /* Not reporting through hooks: a muted dot after the name; the row's tooltip says why. */
  .nohooks b::after { content: ""; display: inline-block; width: 6px; height: 6px; margin: 0 0 1px 6px; border-radius: 50%; background: var(--outline); }
  .hint { margin: 0; padding: 2px 12px 6px; font-size: 12px; color: var(--on-surface-variant); line-height: 17px; }
  .bottom { margin-top: auto; flex: none; padding: 4px 6px; border-top: var(--hair); }
  .bottom .divider { display: none; }
</style>
