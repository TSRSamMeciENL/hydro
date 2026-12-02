<script lang="ts">
  // The desktop drawer's body (artboard design/hydro-compact/06): projects grouped as "This computer" and one group
  // per WSL distro, each row with its avatar chip, waiting badge and branch; the agents by project; Processes and
  // Settings. Loaded right after the shell paints: the drawer itself stays in App.svelte, so its width and background
  // are there from the first frame.
  import type { AgentInfo, Space } from "./api";
  import { machineStatus, type AgentRef } from "./machines";
  import { byProject } from "./agents";
  import { agentLook } from "./agentState";
  import { wslDistro } from "./wsl";
  import { branchLabel, elapsedShort, groupSpaces, projectAvatar, spaceBadge, worktreeEntries } from "./sidebar";
  import Icon from "./Icon.svelte";
  import AgentIcon from "./AgentIcon.svelte";

  let {
    spaces,
    branches,
    repos,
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
    /** Each space's branch from `git/status` (null: none), absent until fetched. */
    branches: Record<string, string | null>;
    /** Each space's repository (`GitStatus.repo`; null or absent: unknown): worktrees of one repo list together. */
    repos: Record<string, string | null>;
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

  const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;
  let groups = $derived(groupSpaces(spaces, wslDistro));
</script>

<!-- A project row; a worktree (`wt`) under its repository shows its branch where the name goes, nothing at the right. -->
{#snippet row(space: Space, wt: boolean)}
  {@const on = space.id === activeSpaceId && page === "console"}
  {@const badge = spaceBadge(space, machineStatus)}
  {@const br = branchLabel(branches[space.id])}
  <li class:wt>
    <button class="nav-item" class:active={on} aria-current={on ? "page" : undefined} onclick={() => onselect(space.id)} title="{wt ? `${space.name}\n` : ''}{space.cwd}
{plural(space.consoles.length, 'console')}">
      {#if wt}
        <Icon name="i-branch" size={16} />
        <span class="text"><b>{br.text && br.text !== "—" ? br.text : space.name}</b></span>
      {:else}
        <span class="av" aria-hidden="true">{projectAvatar(space.name)}</span>
        <span class="text"><b>{space.name}</b></span>
      {/if}
      {#if badge}
        <span class="badge {badge.tone}" title={badge.text}><span class="dot {badge.tone}"></span>{#if badge.tone === "waiting"}<span aria-hidden="true">{badge.count}</span>{/if}<span class="sr">{badge.text}</span></span>
      {/if}
      {#if !wt && br.text}<span class="br" title={br.title}>{br.text}</span>{/if}
    </button>
    <button class="icon-btn sm del" title="Delete space" aria-label="Delete space {space.name}" onclick={() => ondelete(space)}><Icon name="i-close" size={16} /></button>
  </li>
{/snippet}

<div class="brand">
  <span class="logo"><Icon name="i-hydro" size={18} /></span>
  <span class="title-m">Hydro</span>
  <span class="conn" title={error ? `Error: ${error}` : "Connected"}><span class="dot {error ? 'error' : 'done'}"></span>{location.hostname}</span>
</div>
<div class="scroll">
  <div class="section"><span>PROJECTS</span><button class="icon-btn sm mini" title="Open project" aria-label="Open project" onclick={oncreate}><Icon name="i-add" size={16} /></button></div>
  {#each groups as g (g.distro ?? "")}
    <div class="grp">
      {#if g.distro}<span class="wsl">WSL</span>{:else}<Icon name="i-terminal" size={16} />{/if}
      <span class="gl">{g.label}</span>
      <span class="n" title={plural(g.spaces.length, "project")}>{g.spaces.length}</span>
    </div>
    <ul class="spaces">
      {#each worktreeEntries(g.spaces, repos) as e (e.kind === "space" ? e.space.id : `r:${e.key}`)}
        {#if e.kind === "space"}
          {@render row(e.space, false)}
        {:else}
          <!-- Worktrees of one repository: its name, then one row per open worktree named by its branch. -->
          <li class="repo" title={e.key}>
            <span class="av" class:on={page === "console" && e.spaces.some((s) => s.id === activeSpaceId)} aria-hidden="true">{projectAvatar(e.name)}</span>
            <span class="rn">{e.name}</span>
            <span class="n" title={plural(e.spaces.length, "worktree")}>{e.spaces.length}</span>
          </li>
          {#each e.spaces as space (space.id)}{@render row(space, true)}{/each}
        {/if}
      {/each}
    </ul>
  {:else}
    <p class="hint">No projects yet. Use + to open a project folder.</p>
  {/each}
  <div class="divider"></div>
  <div class="section"><span>AGENTS · THIS COMPUTER</span>{#if agents.length}<span class="n">{agents.length}</span>{/if}</div>
  <div class="agents">
    {#each byProject(agents) as p (p.space.id)}
      {@const pb = branches[p.space.id]}
      <div class="pj" title={p.space.cwd}><span class="pn">{p.space.name}</span>{#if pb}<span class="pb"> / {pb}</span>{/if}</div>
      {#each p.agents as a (a.console.id)}
        {@const ago = a.agent.activity ? elapsedShort(a.agent.activity.since, now) : ""}
        <button
          class="nav-item compact"
          class:active={a.console.id === activeConsoleId && page === "console"}
          onclick={() => onopen(a.space.id, a.console.id)}
          title="{tip(a.agent, now, a.console.id)}
{a.space.name} / {a.console.title}"
        >
          <AgentIcon kind={a.agent.kind} label={a.agent.label} state={a.agent.state} size={24} />
          <span class="text" class:nohooks={hooks?.silent(a.agent, a.console.id, now)}>
            <b>{a.agent.label}</b>
            <span class="act"><span class="at">{a.agent.activity?.text ?? a.console.title}</span>{#if ago}<span class="ago">· {ago}</span>{/if}{#if a.console.wsl}<span class="wsl">WSL</span>{/if}</span>
          </span>
          <span class="chip status {a.agent.state}"><span class="dot {a.agent.state}"></span>{agentLook(a.agent.state).label}</span>
        </button>
      {/each}
    {:else}
      <p class="hint">Agents you start in a Hydro console (gentle-shell, claude, codex…) show up here.</p>
    {/each}
  </div>
</div>
<div class="bottom">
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
  /* One scroll for projects and agents (06); the foot stays. */
  .scroll { flex: 1; min-height: 0; overflow: auto; padding: 4px 0 8px; }
  /* Section labels: monospace caps, --outline (5.41:1 on the sidebar); a count or a small button at the right. */
  .section { display: flex; align-items: center; gap: 6px; height: 24px; padding: 0 6px 0 12px; font: 600 11px/14px var(--mono); letter-spacing: 0.08em; color: var(--outline); }
  .section > span:first-child { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .section .n, .grp .n { font-weight: 500; letter-spacing: 0; }
  .mini { width: 20px; height: 20px; color: var(--outline); }
  .mini:hover { color: var(--on-surface); }
  .mini :global(svg) { width: 14px; height: 14px; }
  /* Group headings: Windows ("This computer") and each WSL distro. */
  .grp { display: flex; align-items: center; gap: 6px; height: 24px; padding: 0 8px 0 12px; font: 600 11px/14px var(--mono); letter-spacing: 0.06em; text-transform: uppercase; color: var(--on-surface-variant); }
  .grp + .spaces + .grp { margin-top: 4px; }
  .grp > :global(svg) { width: 14px; height: 14px; color: var(--outline); flex: none; }
  .grp .gl { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .grp .n { color: var(--outline); }
  .wsl { flex: none; padding: 0 4px; border-radius: var(--r-xs); background: var(--surface-highest); color: var(--on-surface-variant); font: 600 10px/14px var(--font); letter-spacing: 0.04em; text-transform: none; }
  .spaces { list-style: none; margin: 0; padding: 0 6px; }
  .spaces li { position: relative; }
  .nav-item.active::before { left: -6px; }
  /* The group heading says WSL; the rows skip app.css's cwd-keyed badge. */
  .spaces .nav-item::after { display: none; }
  /* A project row (26 px): avatar chip, name, waiting badge, branch dimmed at the right. */
  .spaces .nav-item { gap: 8px; }
  .spaces .text b { font-weight: 400; }
  .av { width: 20px; height: 16px; flex: none; display: grid; place-items: center; border-radius: var(--r-xs); background: var(--surface-highest); color: var(--on-surface-variant); font: 600 10px/1 var(--mono); }
  .nav-item.active .av { background: var(--primary-container); color: var(--on-primary-container); }
  .br { flex: 0 1 auto; max-width: 92px; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font: 11px/14px var(--mono); color: var(--outline); }
  .nav-item:hover .br, .nav-item.active .br { color: var(--on-surface-variant); }
  .badge { flex: none; display: inline-flex; align-items: center; gap: 3px; font: 600 11px/14px var(--mono); color: var(--waiting); }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
  .spaces .del { position: absolute; right: 4px; top: 50%; translate: 0 -50%; width: 20px; height: 20px; opacity: 0; }
  .spaces .del :global(svg) { width: 14px; height: 14px; }
  .spaces li:hover .del, .spaces .del:focus-visible { opacity: 1; }
  .spaces li:hover .br, .spaces li:has(.del:focus-visible) .br { visibility: hidden; }
  /* A repository whose worktrees are open (26 px, not a button): avatar, name, how many; its rows sit indented below,
     led by a branch icon under the name. */
  .repo { display: flex; align-items: center; gap: 8px; min-height: var(--row); padding: 3px 8px; font-size: 12.5px; line-height: 16px; color: var(--on-surface); }
  .repo .rn { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .repo .n { flex: none; font: 11px/14px var(--mono); color: var(--outline); }
  .repo .av.on { background: var(--primary-container); color: var(--on-primary-container); }
  .wt .nav-item { padding-left: 36px; }
  .wt .nav-item > :global(svg) { width: 12px; height: 12px; flex: none; color: var(--outline); }
  .wt .nav-item.active > :global(svg) { color: var(--on-surface-variant); }
  .divider { height: 1px; background: var(--outline-variant); margin: 6px 12px; }
  .agents { padding: 0 6px; }
  /* A project heading of the agents: its name in the primary colour, its branch dimmed after it. */
  .agents .pj { padding: 4px 6px 2px 8px; font: 11px/14px var(--mono); color: var(--on-surface-variant); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .agents .pj .pn { color: var(--primary); }
  .agents .pj .pb { color: var(--outline); }
  /* An agent row (40 px): icon, name and state (dot + text, no chip) on the first line, its activity and how long
     ago it said so below. */
  .agents .nav-item { display: grid; grid-template-columns: 16px minmax(0, 1fr) auto; grid-template-rows: 16px 14px; column-gap: 8px; align-items: center; padding: 4px 8px; }
  .agents .nav-item > :global(.agent-ring) { grid-row: 1 / 3; }
  .agents .nav-item :global(.agent-ring svg) { width: 16px; height: 16px; }
  .agents .text { display: contents; }
  .agents .text b { grid-column: 2; grid-row: 1; }
  .agents .act { grid-column: 2 / 4; grid-row: 2; display: flex; align-items: center; gap: 6px; min-width: 0; }
  .agents .act .at { flex: 0 1 auto; min-width: 0; }
  .agents .act .ago { flex: none; font-family: var(--mono); }
  .agents .act .wsl { line-height: 12px; }
  .agents .chip.status { grid-column: 3; grid-row: 1; height: 16px; padding: 0; background: transparent; }
  .agents .chip.status.waiting { color: var(--waiting); }
  .agents .chip.status.idle, .agents .chip.status.starting { color: var(--on-surface-variant); }
  /* Not reporting through hooks: a muted dot after the name; the row's tooltip says why. */
  .nohooks b::after { content: ""; display: inline-block; width: 6px; height: 6px; margin: 0 0 1px 6px; border-radius: 50%; background: var(--outline); }
  .hint { margin: 0; padding: 2px 12px 6px; font-size: 12px; color: var(--on-surface-variant); line-height: 17px; }
  .bottom { flex: none; padding: 4px 6px; border-top: var(--hair); }
  .bottom .nav-item > :global(svg) { width: 16px; height: 16px; color: var(--on-surface-variant); }
  /* One line for Processes/Settings: the name, then its count in the monospace meta style. */
  .bottom .text { flex-direction: row; align-items: baseline; gap: 8px; }
  .bottom .text b { flex: none; }
  .bottom .text span { flex: 1; min-width: 0; text-align: right; font-family: var(--mono); }
</style>
