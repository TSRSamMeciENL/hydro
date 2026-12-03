<script lang="ts">
  // The desktop left panel, open (odd/tasks/sidebar-redesign.md S1-S2, artboard design/hydro-sidebar/01 cases 1 and 2):
  // 40 px project rows with their 28 px avatar, the amber "needs you" badge, the ±N changed files and the branch;
  // the agents block anchored at the bottom at 40-50 % of the panel, always 56 px two-line rows read top to bottom; a
  // filter from 9 projects; Processes and Settings at the foot. Sidebar.svelte draws the brand row and the collapse
  // button; this file is the panel's body, loaded in the same lazy chunk. Worktrees of one repository list together
  // under its name (`worktreeEntries`), each named by its branch.
  import type { AgentInfo, Space } from "./api";
  import { machineStatus, type AgentRef } from "./machines";
  import { agentLook } from "./agentState";
  import { agentRows, branchLabel, changedLabel, matchesProject, needYou, projectAvatar, showsProjectFilter, spaceBadge } from "./sidebar";
  import { worktreeEntries } from "./worktrees";
  import Icon from "./Icon.svelte";
  import AgentIcon from "./AgentIcon.svelte";

  let {
    spaces,
    branches,
    repos = {},
    changed,
    agents,
    activeSpaceId,
    activeConsoleId,
    page,
    settingsOpen,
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
    /** Each space's branch from `git/status` (null: none), absent until fetched. */
    branches: Record<string, string | null>;
    /** How many files each space has changed, absent until fetched. */
    changed: Record<string, number>;
    /** Each space's repository (`GitStatus.repo`; null or absent: unknown): worktrees of one repo list together. */
    repos?: Record<string, string | null>;
    agents: AgentRef[];
    activeSpaceId: string | null;
    activeConsoleId: string | null;
    page: "console" | "processes";
    settingsOpen: boolean;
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

  const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;
  /** The filter box: only drawn from 9 projects (S1), and it searches names and paths. */
  let query = $state("");
  let shown = $derived(query.trim() ? spaces.filter((s) => matchesProject(s, query)) : spaces);
  let waiting = $derived(agents.filter((a) => a.agent.state === "waiting").length);
  let rows = $derived(agentRows(agents, now, (s) => agentLook(s).label));
  let consoles = $derived(spaces.reduce((n, s) => n + s.consoles.length, 0));
</script>

<!-- A project row; a worktree (`wt`) under its repository shows its branch where the name goes, nothing at the right. -->
{#snippet projectItem(space: Space, wt: boolean)}
  {@const on = space.id === activeSpaceId && page === "console"}
  {@const badge = spaceBadge(space, machineStatus)}
  {@const branch = branchLabel(branches[space.id])}
  <!-- A worktree shows its branch as its name, so nothing at the right. -->
  {@const br = wt ? { text: "", title: "" } : branch}
  {@const ch = changedLabel(changed[space.id])}
  <li class:wt>
    <button
      class="nav-item"
      class:active={on}
      aria-current={on ? "page" : undefined}
      onclick={() => onselect(space.id)}
      title="{wt ? `${space.name}\n` : ''}{space.cwd}
{plural(space.consoles.length, 'consola')}"
    >
      {#if wt}
        <Icon name="i-branch" size={16} />
        <span class="text"><b>{branch.text && branch.text !== "—" ? branch.text : space.name}</b></span>
      {:else}
        <span class="av" aria-hidden="true">{projectAvatar(space.name)}</span>
        <span class="text"><b>{space.name}</b></span>
      {/if}
      <span class="pright">
        {#if badge?.tone === "waiting"}
          <span class="wbadge" title={badge.text}>{badge.count}</span>
        {:else if badge}<span class="dot {badge.tone}" title={badge.text}></span>{/if}
        {#if ch}<span class="chg" title={ch.title}>{ch.text}</span>{/if}
        {#if br.text}<span class="br" title={br.title}>{br.text}</span>{/if}
      </span>
    </button>
    <button class="icon-btn sm del" title="Eliminar proyecto" aria-label="Eliminar el proyecto {space.name}" onclick={() => ondelete(space)}><Icon name="i-close" size={16} /></button>
  </li>
{/snippet}

<div class="body">
  <section class="sec" aria-label="Proyectos">
    <div class="sechead">
      <span class="lbl">Proyectos</span>
      <span class="n">{shown.length}</span>
      <button class="icon-btn sm mini" title="Abrir proyecto" aria-label="Abrir proyecto" onclick={oncreate}><Icon name="i-add" size={16} /></button>
    </div>
    {#if showsProjectFilter(spaces.length)}
      <input class="filter" type="search" placeholder="Filtrar proyectos" aria-label="Filtrar proyectos" bind:value={query} />
    {/if}
    <ul class="list spaces">
      {#each worktreeEntries(shown, repos) as e (e.kind === "space" ? e.space.id : `r:${e.key}`)}
        {#if e.kind === "space"}
          {@render projectItem(e.space, false)}
        {:else}
          <!-- Worktrees of one repository: its name, then one row per open worktree named by its branch. -->
          <li class="repo" title={e.key}>
            <span class="av" class:on={page === "console" && e.spaces.some((x) => x.id === activeSpaceId)} aria-hidden="true">{projectAvatar(e.name)}</span>
            <span class="rn">{e.name}</span>
            <span class="n" title={plural(e.spaces.length, "worktree")}>{e.spaces.length}</span>
          </li>
          {#each e.spaces as space (space.id)}{@render projectItem(space, true)}{/each}
        {/if}
      {:else}
        <li><p class="hint">{spaces.length ? "Ningún proyecto coincide con el filtro." : "Aún no hay proyectos. Usa + para abrir una carpeta de proyecto."}</p></li>
      {/each}
    </ul>
  </section>

  <section class="sec agents" aria-label="Agentes">
    <div class="sechead">
      <span class="lbl">Agentes</span>
      <span class="n">{agents.length}</span>
      {#if waiting}<span class="need"><span class="dot waiting"></span>{needYou(waiting)}</span>{/if}
    </div>
    <ul class="list alist">
      {#each rows as row (row.key)}
        {@const a = agents.find((x) => x.console.id === row.key)!}
        {@const on = row.key === activeConsoleId && page === "console"}
        <li>
          <button
            class="nav-item"
            class:active={on}
            class:waiting={row.state === "waiting"}
            onclick={() => onopen(a.space.id, row.key)}
            title="{tip(a.agent, now, row.key)}
{row.project} / {row.console}
{row.title}"
          >
            <span class="ag"><AgentIcon kind={a.agent.kind} label={a.agent.label} state={a.agent.state} size={26} /></span>
            <b><span class="proj"><span class="pname">{row.project}</span>{#if hooks?.silent(a.agent, row.key, now)}<span class="nh" aria-hidden="true"></span>{/if}</span><small>{row.console}</small></b>
            <span class="state {row.state}"><span class="dot {row.state}"></span>{agentLook(row.state).label}</span>
            <span class="act">{row.activity}</span>
          </button>
        </li>
      {:else}
        <li><p class="hint">Los agentes que inicies en una consola de Hydro (gentle-shell, claude, codex…) aparecen aquí.</p></li>
      {/each}
    </ul>
  </section>
</div>

<div class="bottom">
  <button class="nav-item compact" class:active={page === "processes"} onclick={onprocesses}>
    <Icon name="i-cpu" />
    <span class="text"><b>Procesos</b><span>{plural(consoles, "consola")}</span></span>
  </button>
  <button class="nav-item compact" class:active={settingsOpen} onclick={onsettings}>
    <Icon name="i-tune" />
    <span class="text"><b>Ajustes</b></span>
  </button>
</div>

<style>
  /* Two sections, each never past half the panel and scrolling inside it (S1: "no pasa del medio generando scroll
     interno"); the agents' block is anchored at the bottom and at least 40 % tall even with two agents. */
  .body { flex: 1; min-height: 0; display: flex; flex-direction: column; }
  .sec { display: flex; flex-direction: column; min-height: 0; flex: 0 1 auto; max-height: 50%; }
  .sec.agents { margin-top: auto; min-height: 40%; max-height: 50%; flex-shrink: 0; border-top: var(--hair); }
  .sec .list { flex: 1 1 auto; }
  /* Section labels: label caps in the data's own stack, the count beside it, a small button at the right. */
  .sechead { height: 40px; flex: none; display: flex; align-items: center; gap: 8px; padding: 6px 6px 0 14px; }
  .lbl { font: var(--t-label); letter-spacing: 0.08em; text-transform: uppercase; color: var(--outline); flex: none; }
  .n { font: 500 11.5px/16px var(--mono); color: var(--on-surface-variant); }
  .need { display: inline-flex; align-items: center; gap: 5px; font: 600 12px/16px var(--font); color: var(--waiting); }
  .sechead .mini { margin-left: auto; }
  .mini { width: 26px; height: 26px; color: var(--outline); }
  .mini:hover { color: var(--on-surface); }
  .mini :global(svg) { width: 14px; height: 14px; }
  .filter { flex: none; margin: 0 10px 8px; width: calc(100% - 20px); height: 32px; padding: 0 8px; font: var(--t-meta); color: var(--on-surface); background: var(--surface); border: 1px solid var(--outline-variant); border-radius: var(--r-xs); }
  .filter::placeholder { color: var(--outline); }
  .list { list-style: none; margin: 0; min-height: 0; overflow: auto; padding: 2px 0 8px; }

  /* A project row: 40 px, a 28 px avatar, the name at 14/500 and, at the right, the waiting badge, ±N and the branch. */
  .spaces { padding: 2px 6px 8px; }
  .spaces li { position: relative; margin-bottom: 2px; }
  .spaces .nav-item { height: 40px; min-height: 40px; gap: 12px; padding: 0 10px; border-radius: var(--r-sm); }
  .spaces .nav-item.active::before { left: -6px; top: 8px; bottom: 8px; width: 3px; }
  .spaces .text b { font-weight: 500; }
  .av { width: 28px; height: 26px; flex: none; display: grid; place-items: center; border-radius: 6px; background: var(--surface-highest); color: var(--on-surface-variant); font: 600 12px/1 var(--mono); text-transform: lowercase; }
  .nav-item.active .av { background: var(--primary-container); color: var(--on-primary-container); }
  .pright { margin-left: auto; flex: none; display: flex; align-items: center; gap: 8px; max-width: 112px; font: var(--t-meta); color: var(--outline); }
  .br { flex: 0 1 auto; max-width: 84px; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .nav-item:hover .pright, .nav-item.active .pright { color: var(--on-surface-variant); }
  /* "Needs you" in the project row: the amber number only (artboard comment 93crqfdb tightens it to 16 px). */
  .wbadge { flex: none; display: inline-grid; place-items: center; min-width: 16px; height: 16px; padding: 0 3px; border-radius: var(--r-full); background: var(--waiting); color: var(--on-waiting); font: 700 10.5px/16px var(--mono); }
  .chg { flex: none; font-weight: 600; color: var(--waiting); }
  .spaces .del { position: absolute; right: 4px; top: 50%; translate: 0 -50%; width: 20px; height: 20px; opacity: 0; }
  .spaces .del :global(svg) { width: 14px; height: 14px; }
  .spaces li:hover .del, .spaces .del:focus-visible { opacity: 1; }
  /* The branch stays readable while the delete button shows: the row makes room for it and the branch truncates with an
     ellipsis (its title carries the whole name). Never hidden. */
  .spaces li:hover .nav-item, .spaces li:has(.del:focus-visible) .nav-item { padding-right: 26px; }
  .spaces li:hover .br, .spaces li:has(.del:focus-visible) .br { max-width: 52px; }
  /* A repository whose worktrees are open (not a button): avatar, name, how many; its rows sit indented below, led by a
     branch icon where the avatar goes. */
  .repo { display: flex; align-items: center; gap: 12px; height: 40px; padding: 0 10px; color: var(--on-surface); }
  .repo .rn { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 500; }
  .repo .n { flex: none; }
  .repo .av.on { background: var(--primary-container); color: var(--on-primary-container); }
  .wt .nav-item { height: 32px; min-height: 32px; padding-left: 46px; }
  .wt .nav-item > :global(svg) { width: 14px; height: 14px; flex: none; color: var(--outline); }
  .wt .nav-item.active > :global(svg) { color: var(--on-surface-variant); }

  /* An agent row: always two lines, 56 px, whatever the number of agents (S1); the first one sits under the header.
     Space comes from `padding: 8px 10px` alone: `.nav-item`'s 8 px gap would add a third line's worth and make it 64 px. */
  .alist { padding: 4px 6px 6px; }
  .alist li + li { margin-top: 4px; }
  /* 8 px between the columns and 4 px before the console's label: enough for "proyect-hydro consola 1" at the panel's
     296 px, which the artboard draws whole (S10). */
  .alist .nav-item { display: grid; grid-template-columns: 26px minmax(0, 1fr) auto; grid-template-rows: 22px 18px; row-gap: 0; column-gap: 8px; align-items: center; width: 100%; min-height: 56px; padding: 8px 10px; border-radius: var(--r-sm); }
  .alist .nav-item.active { background: var(--row-on); }
  .agents .nav-item.active::before { display: none; }
  .alist .nav-item.waiting { background: var(--waiting-tint); }
  .alist .nav-item.waiting.active { background: var(--row-on); }
  .alist .ag { grid-row: 1 / 3; width: 26px; height: 26px; display: grid; place-items: center; }
  .alist b { display: flex; align-items: baseline; font-weight: 500; overflow: hidden; min-width: 0; }
  /* The project's name is read whole before the console's label gives way (artboard: "proyect-hydro console 1", S10):
     the console shrinks first, and a very long project name keeps its own ellipsis. */
  /* The project keeps its box (flex-shrink 0), so sub-pixel rounding never draws an ellipsis over it; only a name wider
     than the whole row (max-width 100 %) truncates, and the console label gives way first. */
  .alist b .proj { display: flex; align-items: center; flex: 0 0 auto; max-width: 100%; min-width: 0; }
  .alist b .pname { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .alist b small { flex: 0 1000 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; margin-left: 4px; font: var(--t-meta); color: var(--outline); font-weight: 400; }
  .alist .state { display: inline-flex; align-items: center; gap: 6px; font: 500 12px/16px var(--font); white-space: nowrap; }
  .alist .state.working { color: var(--working); }
  .alist .state.waiting { color: var(--waiting); }
  .alist .state.idle, .alist .state.starting { color: var(--on-surface-variant); }
  .alist .act { grid-column: 2 / 4; font: var(--t-meta); color: var(--outline); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0; }
  .nav-item:hover .act, .nav-item.active .act { color: var(--on-surface-variant); }
  .alist .nav-item.waiting .act, .alist .nav-item.waiting b small { color: var(--on-waiting-container); }
  /* Not reporting through hooks: a muted dot after the project name; the row's tooltip says why. It sits outside the
     name's own ellipsis box, so the dot never cuts the last letter of the project (S10). */
  .alist b .nh { flex: none; width: 6px; height: 6px; margin-left: 6px; border-radius: 50%; background: var(--outline); }
  .hint { margin: 0; padding: 2px 8px 6px; font-size: 12px; line-height: 17px; color: var(--on-surface-variant); }

  .bottom { flex: none; display: flex; gap: 4px; padding: 4px; border-top: var(--hair); }
  .bottom .nav-item { min-height: 32px; }
  .bottom .nav-item > :global(svg) { width: 16px; height: 16px; color: var(--on-surface-variant); }
  /* One line each: the name, then its count in the data's own stack. */
  .bottom .text { flex-direction: row; align-items: baseline; gap: 8px; }
  .bottom .text b { flex: none; }
  .bottom .text span { flex: 1; min-width: 0; text-align: right; font-family: var(--mono); }
</style>
