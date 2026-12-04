<script lang="ts">
  // The desktop left panel, open (odd/tasks/sidebar-redesign.md S1-S2, artboard design/hydro-sidebar/01 cases 1 and 2):
  // 40 px project rows with their 28 px avatar, the amber "needs you" badge and the branch;
  // the agents block anchored at the bottom at 40-50 % of the panel, always 56 px two-line rows read top to bottom; a
  // filter from 9 projects; Processes and Settings at the foot. Sidebar.svelte draws the brand row and the collapse
  // button; this file is the panel's body, loaded in the same lazy chunk. Worktrees of one repository list together
  // under its name (`worktreeEntries`), each named by its branch.
  import type { AgentInfo, Space } from "./api";
  import { machineStatus, type AgentRef } from "./machines";
  import { agentLook } from "./agentState";
  import { agentRows, branchLabel, changedLabel, matchesProject, needYou, projectAvatar, spaceBadge } from "./sidebar";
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
    /** Each space's repository (`GitStatus.repo`; null or absent: unknown): worktrees of one repo list together. */
    repos?: Record<string, string | null>;
    /** How many files each space has changed, absent until fetched. */
    changed: Record<string, number>;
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
  /** The filter box, always drawn (S8): it searches project names and paths. */
  let query = $state("");
  let shown = $derived(query.trim() ? spaces.filter((s) => matchesProject(s, query)) : spaces);
  let waiting = $derived(agents.filter((a) => a.agent.state === "waiting").length);
  let rows = $derived(agentRows(agents, now, (s) => agentLook(s).label));

  /** A project tile's tone, one of the mockup's five (artboard 01 `.t-a`…`.t-e`), chosen by its name. */
  function tone(name: string): string {
    let h = 0;
    for (const ch of name.toLowerCase()) h = (h * 31 + (ch.codePointAt(0) ?? 0)) % 5;
    return `t-${"abcde"[h]}`;
  }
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
        {#if br.text}<span class="br" title={br.title}>{br.text}</span>{/if}
        {#if ch}<span class="chg" title={ch.title}>{ch.text}</span>{/if}
      </span>
    </button>
    <button class="icon-btn sm del" title="Eliminar proyecto" aria-label="Eliminar el proyecto {space.name}" onclick={() => ondelete(space)}><Icon name="i-close" size={16} /></button>
  </li>
{/snippet}

<div class="body">
  <section class="sec projects" aria-label="Proyectos">
    <!-- The search field comes first, then the section header (artboard 01). -->
    <label class="filter">
      <Icon name="i-search" size={14} />
      <input type="search" placeholder="Filtrar proyectos" aria-label="Filtrar proyectos" bind:value={query} />
      <kbd>Ctrl K</kbd>
    </label>
    <div class="sechead">
      <span class="lbl">Proyectos</span>
      <span class="n">{shown.length}</span>
      <button class="icon-btn sm mini" title="Abrir proyecto" aria-label="Abrir proyecto" onclick={oncreate}><Icon name="i-folder-plus" size={15} /></button>
    </div>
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
      {#if waiting}<span class="need">{needYou(waiting)}</span>{/if}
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
            <span class="ag"><AgentIcon kind={a.agent.kind} label={a.agent.label} state={a.agent.state} size={20} flat /></span>
            <b><span class="proj"><span class="pname">{row.project}</span></span></b>
            <span class="chip status {row.state}"><span class="dot {row.state}"></span>{agentLook(row.state).label}</span>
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
  <button class="btn" class:on={page === "processes"} aria-current={page === "processes" ? "page" : undefined} onclick={onprocesses}>
    <Icon name="i-cpu" size={15} />Procesos
  </button>
  <button class="btn" class:on={settingsOpen} aria-current={settingsOpen ? "page" : undefined} onclick={onsettings}>
    <Icon name="i-tune" size={15} />Ajustes
  </button>
</div>

<style>
  /* The projects take the remaining space; the agents' block is anchored at the bottom and sized to its content, up to
     half the panel, so no empty area is left under the agents (S4). */
  .body { flex: 1; min-height: 0; display: flex; flex-direction: column; }
  .sec { display: flex; flex-direction: column; min-height: 0; flex: 0 1 auto; max-height: 50%; }
  .sec.projects { flex: 1 1 auto; max-height: none; }
  .sec.agents { margin-top: auto; max-height: 50%; flex-shrink: 0; border-top: var(--hair); }
  .sec .list { flex: 1 1 auto; }
  /* Section labels: label caps in the data's own stack, the count beside it, a small button at the right. */
  /* The mockup's section header (artboard 01 `.sec`): 28 px, 10.5 px UI-font caps, the mono count beside it and, on the
     agents' section, "N te necesita" ending the row. */
  .sechead { height: 28px; flex: none; display: flex; align-items: center; gap: 6px; padding: 0 10px 0 14px; }
  .lbl { font: 600 10.5px/16px var(--font); letter-spacing: 0.06em; text-transform: uppercase; color: var(--outline); flex: none; }
  .n { font-family: var(--mono); letter-spacing: 0; font-size: 11.5px; line-height: 16px; color: var(--outline); margin-right: auto; }
  .need { display: inline-flex; align-items: center; gap: 5px; font: 600 11.5px/16px var(--font); letter-spacing: 0; text-transform: none; color: var(--waiting); }
  .mini { width: 24px; height: 24px; color: var(--outline); }
  .mini:hover { color: var(--on-surface); }
  .mini :global(svg) { width: 15px; height: 15px; }
  /* The drawer's search field is the right panel's (hydro-floating S8): 30 px, --r-sm, the mockup's own field tone. */
  .filter { display: flex; align-items: center; gap: 8px; height: 30px; margin: 8px 10px; padding: 0 10px; border: 1px solid var(--panel-line); border-radius: var(--r-sm); background: var(--search-bg); color: var(--outline); flex: none; }
  .filter:focus-within { border-color: var(--primary); }
  .filter :global(svg) { width: 14px; height: 14px; flex: none; }
  .filter input { border: 0; background: transparent; padding: 0; height: 100%; font-size: 13px; color: var(--on-surface); min-width: 0; width: 100%; }
  .filter input::placeholder { color: var(--outline); }
  .filter kbd { flex: none; padding: 0 4px; border: 1px solid var(--panel-line); border-radius: var(--r-xs); font: 11px/16px var(--mono); color: var(--outline); }
  .list { list-style: none; margin: 0; min-height: 0; overflow: auto; padding: 2px 0 8px; }

  /* A project row: the right tree's 26 px row and 13 px text (S8), an 18 px tile, and at the right the waiting badge,
     the state dot and the branch. */
  .spaces { padding: 2px 6px 8px; }
  .spaces li { position: relative; margin-bottom: 2px; }
  .spaces .nav-item { height: var(--tree-row); min-height: var(--tree-row); gap: 7px; padding: 0 8px; border-radius: var(--r-xs); font: 13px/20px var(--font); }
  .spaces .nav-item.active::before { left: -6px; top: 6px; bottom: 6px; width: 2px; }
  .spaces .text b { font-weight: 500; }
  /* The project tile (artboard 01 `.ptile`): an 18 px square with one uppercase letter, one of five tones. */
  .av { width: 18px; height: 18px; flex: none; display: grid; place-items: center; border-radius: var(--r-xs); font: 700 11px/1 var(--font); text-transform: uppercase; }
  .av.t-a { background: var(--primary-container); color: var(--on-primary-container); }
  .av.t-b { background: var(--secondary-container); color: var(--on-secondary-container); }
  .av.t-c { background: var(--done-container); color: var(--done); }
  .av.t-d { background: var(--surface-highest); color: var(--git-mod); }
  .av.t-e { background: var(--closed-bg); color: var(--error); }
  .pright { margin-left: auto; flex: none; display: flex; align-items: center; gap: 8px; max-width: 112px; font: var(--t-meta); color: var(--outline); }
  .br { flex: 0 1 auto; max-width: 84px; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font: 11px/16px var(--mono); }
  .nav-item:hover .pright, .nav-item.active .pright { color: var(--on-surface-variant); }
  /* "Needs you" in the project row: the amber number only (artboard comment 93crqfdb tightens it to 16 px). */
  .wbadge { flex: none; display: inline-grid; place-items: center; min-width: 16px; height: 16px; padding: 0 3px; border-radius: var(--r-full); background: var(--waiting); color: var(--on-waiting); font: 700 10.5px/16px var(--mono); }
  /* The fork keeps the changed-files count in the project row (upstream's floating design dropped it, S2). */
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

  /* An agent row (artboard 01 `.arow`): always two lines, 52 px, whatever the number of agents (S1); the first one sits
     under the header. Space comes from `padding: 6px 10px 6px 12px` alone: `.nav-item`'s own gap would add a third
     line's worth. */
  .alist { padding: 4px 6px 6px; }
  .alist li + li { margin-top: 4px; }
  /* The mockup's 9 px between the columns and 4 px before the console's label: enough for "proyect-hydro consola 1" at
     the panel's 296 px, which the artboard draws whole (S10). */
  .alist .nav-item { display: grid; grid-template-columns: 20px minmax(0, 1fr) auto; grid-template-rows: 20px 18px; row-gap: 1px; column-gap: 9px; align-items: center; width: 100%; min-height: 52px; padding: 6px 10px 6px 12px; border-radius: var(--r-xs); }
  .alist .nav-item.active { background: var(--row-on); }
  .agents .nav-item.active::before { display: none; }
  .alist .nav-item.waiting { background: var(--waiting-tint); }
  .alist .nav-item.waiting.active { background: var(--row-on); }
  .alist .ag { grid-row: 1 / 3; width: 20px; height: 20px; display: grid; place-items: center; }
  .alist b { display: flex; align-items: baseline; font-weight: 400; overflow: hidden; min-width: 0; }
  /* The project's name is read whole before the console's label gives way (artboard: "proyect-hydro console 1", S10):
     the console shrinks first, and a very long project name keeps its own ellipsis. */
  /* The project keeps its box (flex-shrink 0), so sub-pixel rounding never draws an ellipsis over it; only a name wider
     than the whole row (max-width 100 %) truncates, and the console label gives way first. */
  .alist b .proj { display: flex; align-items: center; flex: 1 1 auto; max-width: 100%; min-width: 0; }
  .alist b .pname { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .alist .state { display: inline-flex; align-items: center; gap: 6px; font: 500 12px/16px var(--font); white-space: nowrap; }
  .alist .state.working { color: var(--working); }
  .alist .state.waiting { color: var(--waiting); }
  .alist .state.idle, .alist .state.starting { color: var(--on-surface-variant); }
  .alist .act { grid-column: 2 / 4; font: 12px/18px var(--font); color: var(--outline); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0; }
  .nav-item:hover .act, .nav-item.active .act { color: var(--on-surface-variant); }
  .alist .nav-item.waiting .act { color: var(--on-waiting-container); }
  .hint { margin: 0; padding: 2px 8px 6px; font-size: 12px; line-height: 17px; color: var(--on-surface-variant); }

  /* The mockup's foot (artboard 01 `.lfoot .bb`): two bordered buttons side by side, 32 px tall, no counts. */
  .bottom { flex: none; display: grid; grid-template-columns: 1fr 1fr; gap: 8px; padding: 10px; border-top: var(--hair); }
  .bottom .btn { height: 32px; justify-content: center; color: var(--on-surface-variant); }
  .bottom .btn.on { background: var(--row-on); color: var(--on-surface); }
  .bottom .btn :global(svg) { width: 15px; height: 15px; flex: none; }
</style>
