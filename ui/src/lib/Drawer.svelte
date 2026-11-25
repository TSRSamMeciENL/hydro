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
  .logo { width: 32px; height: 32px; border-radius: 10px; background: linear-gradient(135deg, var(--primary-container), #003258); color: var(--on-primary-container); display: grid; place-items: center; flex: none; }
  .brand { display: flex; align-items: center; gap: 10px; padding: 4px 8px 8px; }
  /* The desktop app's title bar carries the brand. */
  :global(.chrome) .brand { display: none; }
  .conn { margin-left: auto; display: inline-flex; align-items: center; gap: 6px; font-size: 11px; color: var(--on-surface-variant); min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .new { margin: 4px 0 8px; flex: none; }
  .section { padding: 10px 16px 6px; }
  .spaces { list-style: none; margin: 0; padding: 0; overflow: auto; min-height: 56px; flex-shrink: 1; }
  .spaces li { position: relative; }
  .spaces li.empty { color: var(--on-surface-variant); padding: 8px 16px; font-size: 13px; }
  .spaces .del { position: absolute; right: 4px; top: 50%; translate: 0 -50%; opacity: 0; }
  .spaces li:hover .del, .spaces .del:focus-visible { opacity: 1; }
  .spaces li:hover .stack { visibility: hidden; }
  .stack { display: flex; gap: 6px; }
  .divider { height: 1px; background: var(--outline-variant); margin: 8px 12px; flex: none; }
  .agents { overflow: auto; min-height: 0; flex-shrink: 1; }
  .agents .pj { margin: 8px 12px 2px; color: var(--on-surface-variant); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  /* Not reporting through hooks: a muted dot after the name; the row's tooltip says why. */
  .nohooks b::after { content: ""; display: inline-block; width: 6px; height: 6px; margin: 0 0 1px 6px; border-radius: 50%; background: var(--outline); }
  .hint { margin: 0 16px 6px; font-size: 12px; color: var(--on-surface-variant); line-height: 1.4; }
  .bottom { margin-top: auto; flex: none; }

  /* Windows narrower than the three columns. */
  @media (max-width: 999px) {
    .nav-item { min-height: 48px; }
  }
</style>
