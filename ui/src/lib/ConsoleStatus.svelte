<script lang="ts">
  // The console's context bar (artboard design/hydro-sidebar/01, sidebar-redesign S3): branch, "N changes" and "#N open"
  // buttons that open the changed files or the pull request in the centre, the agent with its state and its activity
  // truncated. A narrow desktop window (761-999 px) shows the Terminal · Files · Changes N · History · PRs N switch at its
  // right end instead of the two buttons (cases 5-6). Only what Hydro knows: no model, context, cost, CI or ahead/behind.
  // On the phone (`phone`, artboard 03 screen 3) one line over the key bar: branch ±changed, then the activity; the agent
  // and its state are in the top bar.
  import { untrack } from "svelte";
  import { api, type GitStatus, type PullList, type PullRequest, type Space } from "./api";
  import { agentLook } from "./agentState";
  import { branchLabel, changedLabel, elapsedShort, statusText } from "./sidebar";
  import { contextModel, modeEntries, type ModeKey } from "./contextBar";
  import Icon from "./Icon.svelte";
  import AgentIcon from "./AgentIcon.svelte";

  let {
    token,
    space,
    consoleId,
    machine,
    now,
    hooks,
    phone = false,
    narrow = false,
    tight = false,
    mode = "terminal",
    review = null,
    onmode,
    onchanges,
    onpr,
    oncontext,
    onredraw,
  }: {
    token: string;
    space: Space | null;
    consoleId: string | null;
    machine: string | undefined;
    now: number;
    hooks: typeof import("./hooks") | null;
    phone?: boolean;
    /** A narrow desktop window: the mode switch replaces the two buttons. */
    narrow?: boolean;
    /** Too little room for the agent and the activity (the panel is open at half screen): the switch gets the width. */
    tight?: boolean;
    mode?: "terminal" | "files" | "changes" | "history" | "prs";
    /** The review tab on screen, so its button draws as pressed. */
    /** The review tab on screen, so its button draws as pressed (a commit's tab is neither button). */
    review?: "changes" | "pr" | "commit" | null;
    onmode?: (m: ModeKey) => void;
    onchanges?: () => void;
    onpr?: (number: number) => void;
    /** What the bar knows: App keeps it for the centre's review tabs ("Changes 7", "#42"). */
    oncontext?: (c: { changed: number | null; pr: number | null }) => void;
    /** Shows the console again after a blank or blurry screen (App's active terminal); absent on the phone. */
    onredraw?: () => void;
  } = $props();

  let con = $derived(space?.consoles.find((c) => c.id === consoleId) ?? null);
  let agent = $derived(con?.agent ?? null);
  /** The space's git status (null: not a repository, or it failed), kept with the space it belongs to. */
  let git = $state<{ id: string; status: GitStatus | null } | null>(null);
  let shown = $derived(space && git?.id === space.id ? git.status : undefined);
  /** The space's open pull requests (null: GitHub not set up, or the list failed), kept with its space. */
  let pulls = $state<{ id: string; list: PullRequest[] | null } | null>(null);
  let prs = $derived(space && pulls?.id === space.id ? pulls.list : undefined);
  // Fetched for the space on screen, again when its agent changes state (a finished step may have changed files; not
  // on every tool call, which would run git once per call), and every 30 s while the page is visible. The pull requests
  // ride along with that same refresh and the same route the PRs panel reads, so nothing polls twice.
  let spaceId = $derived(space?.id ?? null);
  let trigger = $derived(agent?.state);
  $effect(() => {
    const id = spaceId;
    void trigger;
    if (!id) return;
    let stale = false;
    const load = () => {
      if (document.visibilityState === "hidden") return;
      api<GitStatus>(token, "GET", `/spaces/${id}/git/status`).then(
        (s) => !stale && (git = { id, status: s }),
        () => !stale && (git = { id, status: null }),
      );
      api<PullList>(token, "GET", `/spaces/${id}/github/prs?state=open`).then(
        (l) => !stale && (pulls = { id, list: l.prs }),
        () => !stale && (pulls = { id, list: null }),
      );
    };
    load();
    const timer = setInterval(load, 30_000);
    return () => {
      stale = true;
      clearInterval(timer);
    };
  });
  let br = $derived(shown === undefined ? branchLabel(undefined) : branchLabel(shown?.branch ?? null));
  let changed = $derived(changedLabel(shown?.files.length));
  let changedCount = $derived(shown === undefined ? null : (shown?.files.length ?? 0));
  let bar = $derived(contextModel({ changed: changedCount, prs: prs ?? null, branch: shown === undefined ? null : (shown?.branch ?? null), narrow }));
  let modes = $derived(modeEntries(changedCount, prs?.length ?? null));
  let health = $derived(agent && con && hooks ? hooks.hookHealth(agent, con.id, now) : null);
  let ago = $derived(agent?.activity ? elapsedShort(agent.activity.since, now) : "");
  /** The agent segment's tooltip: who it is, its state and whether its hooks report. */
  let whoTip = $derived(
    agent
      ? [`${agent.label}: ${agentLook(agent.state).words}`, con && hooks && health !== null ? hooks.hookTip(health) : ""].filter(Boolean).join("\n")
      : "",
  );

  // App keeps what the bar knows for the centre's review tab labels; it hears it once per change, not per render.
  $effect(() => {
    const c = { changed: changedCount, pr: bar.pr?.number ?? null };
    if (!space) return;
    untrack(() => oncontext?.(c));
  });
</script>

{#if space && con && phone}
  {@const st = statusText(agent, con, now)}
  <div class="cs phone" role="group" aria-label="Estado de la consola">
    {#if br.text}
      <span class="pbr" title={br.title}><Icon name="i-branch" size={16} /><span class="t">{br.text}</span></span>
      {#if changed}<span class="chg" title={changed.title}>{changed.text}</span>{/if}
    {/if}
    <span class="grow"></span>
    <span class="pact" title={st.title}>{st.text}</span>
  </div>
{:else}
  <div class="cs" class:tight role="group" aria-label="Contexto de la consola" title={space ? `${machine ? `${machine} › ` : ""}${space.name}` : undefined}>
    {#if space}
      <!-- Where first, as "machine › project" with the project in the primary colour, then its branch. -->
      <span class="where" title={space.cwd}>{#if machine}<span class="mach">{machine} ›</span>{/if}<b class="proj">{space.name}</b></span>
    {/if}
    {#if br.text}
      <span class="brseg" title={br.title}><Icon name="i-branch" size={16} /><span class="t br">{br.text}</span></span>
    {/if}
    {#if space && con && bar.buttons}
      <span class="sep"></span>
      {#if bar.changes}
        <button class="pill chg" class:on={review === "changes"} aria-pressed={review === "changes"} title={bar.changes.label} aria-label={bar.changes.label} onclick={() => onchanges?.()}>
          <Icon name="i-diff" size={16} /><b>{bar.changes.count}</b> {bar.changes.count === 1 ? "cambio" : "cambios"}
        </button>
      {/if}
      {#if bar.pr}
        <button class="pill pr" class:on={review === "pr"} aria-pressed={review === "pr"} title={bar.pr.label} aria-label={bar.pr.label} onclick={() => onpr?.(bar.pr!.number)}>
          <Icon name="i-pr" size={16} /><b>#{bar.pr.number}</b> {bar.pr.state === "draft" ? "borrador" : "abierto"}
        </button>
      {/if}
    {/if}
    {#if space && con}
      <span class="sep" class:hide={tight}></span>
      <span class="who" class:hide={tight} title={whoTip}>
        {#if agent}
          <AgentIcon kind={agent.kind} label={agent.label} size={18} /><span class="dot {agent.state}"></span><span class="state {agent.state}">{agentLook(agent.state).label}</span>
        {:else}
          <Icon name="i-terminal" size={16} /><span class="t">{con.name?.trim() || con.title}</span>{#if con.exited}<span class="state">finalizada</span>{/if}
        {/if}
        {#if con.wsl}<span class="wsl" title="Corre en WSL {con.wsl}">WSL</span>{/if}
      </span>
      {#if agent?.activity}
        <span class="sep" class:hide={tight}></span>
        <span class="act" class:hide={tight} title={agent.activity.text}>{agent.activity.text}{ago ? ` · ${ago}` : ""}</span>
      {/if}
    {/if}
    <span class="grow"></span>
    {#if onmode}
      <div class="modes" role="tablist" aria-label="Vista central">
        {#each modes as m (m.key)}
          <button role="tab" aria-selected={mode === m.key} class:on={mode === m.key} onclick={() => onmode?.(m.key)}>{m.label}{#if m.count}<span class="c">{m.count}</span>{/if}</button>
        {/each}
      </div>
    {/if}
    {#if onredraw}
      <button class="icon-btn sm rd" title="Redibujar terminal" aria-label="Redibujar terminal" onclick={onredraw}><Icon name="i-refresh" size={16} /></button>
    {/if}
  </div>
{/if}

<style>
  .cs { display: flex; align-items: center; gap: 6px; height: var(--row); padding: 0 8px 0 10px; border-bottom: var(--hair); background: var(--surface); font: var(--t-meta); color: var(--on-surface-variant); white-space: nowrap; overflow: hidden; }
  /* Segments split by hairlines: only the activity gives way; long names are capped with an ellipsis. */
  .sep { width: 1px; height: 16px; background: var(--outline-variant); flex: none; margin: 0 4px; }
  .where { flex: none; display: inline-flex; align-items: baseline; gap: 0.5ch; min-width: 0; white-space: nowrap; }
  .mach { display: inline-block; flex: none; max-width: 16ch; overflow: hidden; text-overflow: ellipsis; color: var(--on-surface-variant); }
  .proj { display: inline-block; max-width: 24ch; overflow: hidden; text-overflow: ellipsis; color: var(--primary); font-weight: 600; }
  .brseg { display: inline-flex; align-items: center; gap: 6px; min-width: 0; flex: none; color: var(--on-surface); }
  .brseg > :global(svg) { width: 14px; height: 14px; flex: none; color: var(--outline); }
  .grow { flex: 1; }
  .t { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .br { max-width: 24ch; color: var(--on-surface); font: 12px/16px var(--mono); }
  .chg { color: var(--waiting); flex: none; }
  .brseg .t.br { max-width: 24ch; }
  /* The two buttons (artboard 01 case 1): a 24 px pill on a hairline; the number in its own colour. */
  .pill { display: inline-flex; align-items: center; gap: 6px; height: 24px; padding: 0 8px; border: 1px solid var(--outline-variant); border-radius: var(--r-xs); background: transparent; color: var(--on-surface-variant); font: var(--t-meta); flex: none; }
  .pill:hover { border-color: var(--outline); color: var(--on-surface); }
  .pill.on { border-color: var(--primary); background: var(--row-on); color: var(--on-surface); }
  .pill > :global(svg) { width: 14px; height: 14px; flex: none; }
  .pill b { font-weight: 600; }
  .pill.chg b { color: var(--waiting); }
  .pill.pr b { color: var(--done); }
  .who { display: inline-flex; align-items: center; gap: 6px; min-width: 0; flex: none; }
  .who > :global(svg) { width: 14px; height: 14px; flex: none; color: var(--outline); }
  .who .t { max-width: 24ch; }
  .act { flex: 0 1000 auto; min-width: 40px; overflow: hidden; text-overflow: ellipsis; }
  .state { flex: none; }
  .state.working { color: var(--working); }
  .state.waiting { color: var(--waiting); }
  .dot { width: 6px; height: 6px; }
  .wsl { flex: none; padding: 0 4px; border-radius: var(--r-xs); background: var(--surface-highest); color: var(--on-surface-variant); font: 600 10px/14px var(--font); letter-spacing: 0.04em; }
  .hide { display: none; }
  /* The narrow desktop's switch (cases 5-6): 24 px tabs on one hairline, blocked when selected. */
  .modes { display: inline-flex; border: 1px solid var(--outline-variant); border-radius: var(--r-xs); overflow: hidden; flex: none; }
  .modes button { height: 22px; padding: 0 8px; border-radius: 0; background: transparent; color: var(--on-surface-variant); font: var(--t-meta); white-space: nowrap; }
  .modes button + button { border-left: 1px solid var(--outline-variant); }
  .modes button.on { background: var(--secondary-container); color: var(--on-secondary-container); }
  .modes .c { margin-left: 4px; font-weight: 600; color: var(--waiting); }
  /* Redraw: the last control on the line, on the terminal's own palette so it reads as chrome. 24 px, the row's height,
     also on a coarse pointer, where app.css makes icon buttons 32 px and the line would clip it. */
  .cs .icon-btn.rd { width: 24px; height: 24px; margin-left: 4px; color: var(--outline); }
  .cs .icon-btn.rd:hover { color: var(--on-surface); }
  /* Phone: 26 px over the key bar, on the terminal's surface; the branch and the activity share the line. */
  .cs.phone { height: 26px; gap: 8px; border-bottom: 0; border-top: var(--hair); background: var(--surface-lowest); font-size: 11px; }
  .pbr { display: inline-flex; align-items: center; gap: 4px; flex: none; max-width: 55%; overflow: hidden; color: var(--on-surface); }
  .pbr > :global(svg) { width: 12px; height: 12px; flex: none; color: var(--outline); }
  .pbr .t { max-width: none; }
  .pact { flex: 0 1 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; color: var(--outline); }
  /* The console frame is a size container (App.svelte .viewport): narrow frames cap the branch. */
  @container (max-width: 860px) {
    .br, .brseg .t.br, .proj { max-width: 16ch; }
  }
</style>
