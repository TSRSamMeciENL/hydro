<script lang="ts">
  // A project on the phone (hydro-floating S1 + S13, artboard design/hydro-floating/08 screens 3-4): a compact 44 px
  // top bar (project, the agent's state, the console), then the console chips, the question bar while the agent waits,
  // and the status line over the key bar, with the project's sections (Consolas…Historial) back as the bottom
  // navigation, as the user asked: "deja las pestañas nomas arriba". The project menu (closing a console lives there,
  // or a long press on its chip: the chips have no ✕ in the thumb zone) sits over it. Loaded when the phone shell
  // mounts; the console chips, the banner, the terminal and the key bar are App.svelte's snippets, so the terminal and
  // its state stay in the shell.
  import type { Component, Snippet } from "svelte";
  import { errorMessage, type AgentInfo, type Console, type Space } from "./api";
  import type { Banner } from "./tabs";
  import { machineAgents, type Machine, type MachineState } from "./machines";
  import type { ProjectTab } from "./mobile";
  import { agentLook } from "./agentState";
  import { waitingAcross } from "./agents";
  import { branchLabel, questionBar } from "./sidebar";
  import { consoleLabel, moveBounds } from "./consoleTabs";
  import Sheet from "./Sheet.svelte";
  import ConsoleRename from "./ConsoleRename.svelte";
  import Icon from "./Icon.svelte";
  import AgentIcon from "./AgentIcon.svelte";

  type ReviewView = "files" | "changes" | "history" | "prs";
  let {
    tab,
    here,
    branch,
    agent,
    machineName,
    now,
    error,
    banner,
    counts,
    activeConsoleId,
    review,
    menu,
    typing,
    touch,
    session,
    machines,
    spaces,
    probes,
    loaders,
    consoleTabs,
    bannerBar,
    terminalView,
    keyBar,
    onback,
    onfocus,
    onreview,
    onmenu,
    ontyping,
    ontab,
    onnewconsole,
    ondelete,
    onkill,
    onreveal,
    onrename,
    onmove,
    machineId,
  }: {
    tab: ProjectTab;
    here: Space;
    /** The project's git branch (`undefined` until it loads, `null` without one); shown beside the name. */
    branch?: string | null;
    agent: AgentInfo | null;
    machineName: string | undefined;
    now: number;
    error: string | null;
    banner: Banner | null;
    /** The Revisión counts the console bar knows: changed files and open pull requests (item 10). */
    counts: { changes: number | null; prs: number | null };
    activeConsoleId: string | null;
    review: "changes" | "prs";
    menu: "machine" | "project" | null;
    typing: boolean;
    touch: boolean;
    session: string;
    machines: Machine[];
    spaces: Space[];
    probes: Record<string, { state: MachineState; spaces: Space[] | null }>;
    loaders: Record<ReviewView, () => Promise<{ default: Component<any> }>>;
    consoleTabs: Snippet<[Space]>;
    bannerBar: Snippet<[Banner]>;
    terminalView: Snippet;
    keyBar: Snippet<[boolean]>;
    onback: () => void;
    onfocus: () => void;
    onreview: (r: "changes" | "prs") => void;
    onmenu: (m: "project" | null) => void;
    ontyping: (on: boolean) => void;
    ontab: (t: ProjectTab) => void;
    onnewconsole: () => void;
    ondelete: (space: Space) => void;
    /** Ends a console. */
    onkill: (id: string) => void;
    /** Saves a console's name from the sheet (`null` = the automatic title). */
    onrename: (id: string, name: string | null) => void;
    /** `-1` left, `+1` right: the chip menu's moves, which send the console order. */
    onmove: (id: string, delta: number) => void;
    onreveal: (machine: string, id: string) => void;
    /** The machine on screen: on a linked one `spaces` are its spaces, not this machine's. */
    machineId: string | undefined;
  } = $props();

  const loadAgents = () => import("./AgentsList.svelte");
  const loadStatus = () => import("./ConsoleStatus.svelte");
  /** For the Agents tab and its badge: on a linked machine its own spaces are `spaces` (fresher than its probe), and
   * this machine's are not loaded (null). */
  let remote = $derived(machines.some((m) => m.id === machineId && !m.current));
  let mine = $derived(remote ? null : spaces);
  let known = $derived(remote && machineId ? { ...probes, [machineId]: { state: "online" as const, spaces } } : probes);
  let waitingAll = $derived(waitingAcross(machines, mine, known, machineAgents).length);
  let question = $derived(tab === "consoles" ? questionBar(agent, now) : null);
  /** The console the menu closes: the one long-pressed, else the one on screen. */
  let menuConsole = $state<string | null>(null);
  let target = $derived(here.consoles.find((c) => c.id === (menuConsole ?? activeConsoleId)) ?? null);
  /** The console whose name the sheet edits (S6); null while it is closed. */
  let renaming = $state<Console | null>(null);

  function openMenu(consoleId: string | null) {
    menuConsole = consoleId;
    onmenu("project");
  }

  /** A long press (contextmenu) on a console chip opens the project menu for that console. */
  function chipMenu(e: MouseEvent) {
    const key = (e.target as Element).closest?.("[data-key]")?.getAttribute("data-key");
    if (!key?.startsWith("c:")) return;
    e.preventDefault();
    openMenu(key.slice(2));
  }

  /** "Rename" in the chip's menu: the sheet, over the project. */
  function startRename(c: Console) {
    onmenu(null);
    renaming = c;
  }

  /** The sheet's Save and "Use automatic name": the same route the PC uses. */
  function saveName(name: string | null) {
    const c = renaming;
    renaming = null;
    if (c) onrename(c.id, name);
  }

  function moveConsole(c: Console, delta: number) {
    onmenu(null);
    onmove(c.id, delta);
  }
  const projectTabs: [ProjectTab, string, string][] = [
    ["consoles", "Consolas", "i-terminal"],
    ["agents", "Agentes", "i-agent"],
    ["review", "Revisión", "i-diff"],
    ["files", "Archivos", "i-files"],
    ["history", "Historial", "i-history"],
  ];
  const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;
  /** The console on screen; its label is the header's second line while the Consolas tab is open. */
  let activeConsole = $derived(here.consoles.find((c) => c.id === activeConsoleId) ?? null);
  let tabLabel = $derived(projectTabs.find(([t]) => t === tab)?.[1] ?? "");
  /** The Revisión header's second line: "Revisión · 12 cambios" (artboard 08 screen 4). */
  let reviewCount = $derived(counts.changes === null ? null : plural(counts.changes, "cambio"));
  /** The branch chip beside the name, worded like the projects list, so a worktree's branch is always in sight. */
  let br = $derived(branchLabel(branch));
  let subtitle = $derived(tab === "consoles" && activeConsole ? consoleLabel(activeConsole) : tab === "review" && reviewCount ? `Revisión · ${reviewCount}` : tabLabel);
</script>

<header class="ptop">
  <button class="icon-btn" aria-label="Volver a proyectos" onclick={onback}><Icon name="i-back" size={20} /></button>
  {#if agent}<AgentIcon kind={agent.kind} label={agent.label} state={agent.state} size={24} />{/if}
  <span class="t" class:gap={!!agent}>
    <span class="tl">
      <b title={machineName ? `${machineName} › ${here.name}` : here.name}>{here.name}</b>
      {#if br.text}<span class="pbranch" title={br.title}><Icon name="i-branch" size={12} /><span>{br.text}</span></span>{/if}
    </span>
    <span class="ps">
      {#if agent}
        <button class="state {agent.state}" onclick={onfocus} title="Ir a la consola del agente"><span class="dot {agent.state}"></span>{agentLook(agent.state).label}</button>
        <span class="sep"> · </span>
      {/if}{subtitle}
    </span>
  </span>
  <button class="icon-btn" aria-label="Menú del proyecto" title="Menú del proyecto" onclick={() => openMenu(null)}><Icon name="i-more-v" size={20} /></button>
</header>
{#if error}<div class="error">{error}</div>{/if}
<div class="pbody">
  {#if tab === "consoles"}
    {#if here.consoles.length}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="chips" oncontextmenu={chipMenu}>{@render consoleTabs(here)}</div>
    {/if}
    {#if question}<div class="ask" role="status"><b>{question.text}</b>{#if question.ago}<span>{question.ago}</span>{/if}</div>{/if}
    {#if banner && !banner.active}{@render bannerBar(banner)}{/if}
    <div class="viewport" onfocusin={(e) => ontyping(touch && e.target instanceof HTMLTextAreaElement)} onfocusout={() => ontyping(false)}>
      {#if activeConsoleId}
        {@render terminalView()}
      {:else}
        <div class="placeholder"><button class="btn tonal" onclick={onnewconsole}><Icon name="i-add" size={18} />Abrir una consola en {here.name}</button></div>
      {/if}
    </div>
    {#if activeConsoleId}
      <!-- The status line keeps its height while it loads; it steps aside with the nav while the keyboard is up. -->
      {#if !typing}
        <div class="pstatus">
          {#await loadStatus() then view}<view.default token={session} space={here} consoleId={activeConsoleId} machine={machineName} {now} hooks={null} phone />{:catch e}<div class="sfail" role="alert">{errorMessage(e)}</div>{/await}
        </div>
      {/if}
      <!-- Over the bottom navigation the nav owns the safe area, so the key bar only pads it when it is the last bar. -->
      {@render keyBar(!typing)}
    {/if}
  {:else if tab === "agents"}
    <div class="viewport">
      {#await loadAgents() then view}
        <view.default {machines} spaces={mine} probes={known} {now} onopen={onreveal} />
      {/await}
    </div>
  {:else}
    {#if tab === "review"}
      <div class="seg">
        <button class:on={review === "changes"} onclick={() => onreview("changes")}>Cambios{#if counts.changes !== null}<span class="mono">{counts.changes}</span>{/if}</button>
        <button class:on={review === "prs"} onclick={() => onreview("prs")}>PRs{#if counts.prs !== null}<span class="mono">{counts.prs}</span>{/if}</button>
      </div>
    {/if}
    {#key `${tab}:${review}`}
      {#await loaders[tab === "review" ? review : tab]()}
        <div class="placeholder">Cargando…</div>
      {:then view}
        <div class="viewport"><view.default token={session} space={here} compact={true} /></div>
      {:catch e}
        <div class="alert">{errorMessage(e)}</div>
      {/await}
    {/key}
  {/if}
</div>
{#if !typing}
  <nav class="pnav" aria-label="Secciones del proyecto">
    {#each projectTabs as [t, label, icon]}
      {@const waits = t === "agents" ? waitingAll : 0}
      <button class:on={tab === t} aria-current={tab === t ? "page" : undefined} onclick={() => ontab(t)}>
        <span class="pill"><Icon name={icon} size={20} />{#if waits}<span class="app-badge waiting">{waits}</span>{/if}</span>{label}
      </button>
    {/each}
  </nav>
{/if}
{#if menu === "project"}
  <Sheet title={here.name} onclose={() => onmenu(null)}>
    <p class="sheet-sub">{here.cwd}</p>
    <button class="opt" onclick={() => { ontab("consoles"); onnewconsole(); }}><Icon name="i-add" /><span class="tx"><b>Nueva consola</b><span>Una shell en este proyecto</span></span></button>
    {#if target}
      {@const c = target}
      {@const bounds = moveBounds(here.consoles.map((k) => k.id), c.id)}
      <button class="opt" onclick={() => startRename(c)}><Icon name="i-tune" /><span class="tx"><b>Renombrar</b><span>{consoleLabel(c)}</span></span></button>
      <button class="opt" disabled={!bounds.left} onclick={() => moveConsole(c, -1)}><Icon name="i-back" /><span class="tx"><b>Mover a la izquierda</b><span>{bounds.left ? "Una posición antes" : "Ya es la primera"}</span></span></button>
      <button class="opt" disabled={!bounds.right} onclick={() => moveConsole(c, 1)}><Icon name="i-chev-r" /><span class="tx"><b>Mover a la derecha</b><span>{bounds.right ? "Una posición después" : "Ya es la última"}</span></span></button>
      <button class="opt" onclick={() => { onmenu(null); onkill(c.id); }}><Icon name="i-terminal" /><span class="tx"><b>Cerrar la consola {consoleLabel(c)}</b><span>{c.agent ? `Termina ${c.agent.label} y sus procesos` : "Termina sus procesos"}</span></span></button>
    {/if}
    <button class="opt danger" onclick={() => ondelete(here)}><Icon name="i-close" /><span class="tx"><b>Eliminar proyecto</b><span>Cierra sus {plural(here.consoles.length, "consola")}</span></span></button>
  </Sheet>
{/if}
{#if renaming}
  <ConsoleRename console={renaming} onsave={saveName} onclose={() => (renaming = null)} />
{/if}

<style>
  div.error { background: var(--closed-bg); color: var(--error); padding: 4px 10px; margin: 6px 6px 0; border-radius: var(--r-xs); font-size: 12px; }
  /* The compact phone header (S13, artboard 08 `.ptop`): 44 px, a 15 px one-line title, an 11.5 px second line. */
  .ptop { display: flex; align-items: center; gap: 4px; min-height: calc(var(--p-top-compact) + env(safe-area-inset-top)); padding: env(safe-area-inset-top) 4px 0 6px; border-bottom: var(--hair); flex: none; min-width: 0; }
  .ptop .icon-btn { width: 34px; height: 34px; border-radius: var(--r-xs); flex: none; color: var(--on-surface-variant); }
  .ptop .t { flex: 1; min-width: 0; display: flex; flex-direction: column; padding-left: 4px; }
  .ptop .t.gap { margin-left: 4px; }
  .ptop .t b { font-size: 15px; font-weight: 600; line-height: 19px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  /* The title line: the name, then the branch chip; both shrink, the name first keeps at least a few letters. */
  .ptop .tl { display: flex; align-items: center; gap: 6px; min-width: 0; }
  .ptop .tl b { flex: 0 1 auto; min-width: 3em; }
  .ptop .pbranch { flex: 0 1 auto; min-width: 0; max-width: 60%; display: inline-flex; align-items: center; gap: 3px; height: 18px; padding: 0 6px; border-radius: var(--r-xs); background: var(--surface-high); color: var(--on-surface-variant); font: 500 11px/18px var(--mono); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ptop .pbranch > :global(svg) { flex: none; }
  .ptop .pbranch > span { overflow: hidden; text-overflow: ellipsis; }
  .ptop .ps { display: flex; align-items: center; gap: 0; min-width: 0; font-size: 11.5px; line-height: 14px; color: var(--outline); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ptop .ps .state { display: inline-flex; align-items: center; gap: 5px; padding: 0; background: transparent; border-radius: var(--r-xs); color: var(--outline); font-size: 11.5px; font-weight: 600; }
  .ptop .ps .state.waiting { color: var(--waiting); }
  .ptop .ps .state.error { color: var(--error); }
  .ptop .ps .state.working { color: var(--working); }
  .ptop .t > span .sep { flex: none; }
  /* The project's sections, back at the bottom as the app's phone bar (`.pnav` in App.svelte): 64 px of a translucent
     tone plus the safe area, 20 px glyphs over an 11.5 px label and a 52x28 pill on --row-on for the open section. It
     steps aside with the status line while the terminal's keyboard is up, so the key bar keeps the thumb zone. */
  .pnav { display: grid; grid-auto-flow: column; grid-auto-columns: 1fr; min-height: calc(var(--p-nav-h) + env(safe-area-inset-bottom)); padding: 0 0 env(safe-area-inset-bottom); background: var(--p-nav-bg); border-top: var(--hair); flex: none; }
  .pnav button { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 3px; padding: 0; background: transparent; border-radius: 0; font-size: 11.5px; line-height: 15px; font-weight: 400; color: var(--outline); }
  .pnav button:hover, .pnav button:active { box-shadow: none; }
  .pnav .pill { position: relative; width: 52px; height: 28px; border-radius: var(--r-full); display: grid; place-items: center; }
  .pnav .app-badge { top: -4px; right: 2px; }
  .pnav .on { color: var(--on-surface); }
  .pnav .on .pill { background: var(--row-on); color: var(--primary); }
  /* The Revisión switch (artboard 08 `.seg`), above the list inside the body. */
  .seg { display: inline-flex; gap: 2px; margin: 8px 12px; padding: 2px; align-self: flex-start; border-radius: var(--r-sm); border: 1px solid var(--panel-line); background: color-mix(in srgb, var(--surface-lowest) 35%, transparent); flex: none; }
  .seg button { height: 28px; padding: 0 12px; border-radius: var(--r-xs); background: transparent; font-size: 12px; color: var(--outline); }
  .seg button.on { background: var(--surface-high); color: var(--on-surface); }
  .seg .mono { margin-left: 4px; font: 600 11px var(--mono); }
  .viewport { position: relative; flex: 1; min-height: 0; container-type: inline-size; }
  .pbody { flex: 1; min-height: 0; position: relative; display: flex; flex-direction: column; }
  .pbody > .viewport { flex: 1; }
  .chips { flex: none; }
  /* The agent's question pinned over the terminal (screen 3): the violet container, 12.5 px, 10:1. */
  .ask { display: flex; align-items: center; gap: 8px; min-height: 32px; padding: 6px 12px; background: var(--waiting-container); color: var(--on-waiting-container); font-size: 12.5px; line-height: 17px; flex: none; }
  .ask b { flex: 1; min-width: 0; font-weight: 600; overflow-wrap: anywhere; display: -webkit-box; -webkit-line-clamp: 3; line-clamp: 3; -webkit-box-orient: vertical; overflow: hidden; }
  .ask span { flex: none; font: 11px/14px var(--mono); }
  .pstatus { height: 26px; flex: none; }
  .sfail { height: 100%; padding: 0 10px; border-top: var(--hair); color: var(--error); font: 11px/25px var(--mono); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  /* Project menu: the path in the monospace meta style, then 48 px options split by hairlines. */
  .sheet-sub { margin: 0; padding: 2px 20px 8px; font: 11.5px/16px var(--mono); color: var(--on-surface-variant); overflow-wrap: anywhere; }
  .opt { width: 100%; display: flex; align-items: center; gap: 14px; min-height: 48px; padding: 6px 20px; border-radius: 0; background: transparent; text-align: left; }
  .opt + .opt { border-top: 1px solid var(--panel-line); }
  .opt > :global(svg) { color: var(--on-surface-variant); }
  .opt .tx { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .opt .tx b { font-size: 14px; line-height: 19px; font-weight: 500; }
  .opt .tx span { font-size: 12px; line-height: 16px; color: var(--on-surface-variant); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .opt.danger, .opt.danger > :global(svg) { color: var(--error); }
  .opt:disabled { opacity: 0.5; }
</style>
