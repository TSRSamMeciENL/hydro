<script lang="ts">
  // The console's context bar (artboard design/hydro-sidebar/01, sidebar-redesign S3): branch, "N changes" and "#N open"
  // buttons that open the changed files or the pull request in the centre, the agent with its state and its activity
  // truncated. A narrow desktop window (761-999 px) shows the Terminal · Files · Changes N · History · PRs N switch at its
  // right end instead of the two buttons (cases 5-6). Only what Hydro knows: no model, context, cost, CI or ahead/behind.
  // On the phone (`phone`, artboard 03 screen 3) one line over the key bar: branch ±changed, then the activity; the agent
  // and its state are in the top bar.
  import { untrack } from "svelte";
  import { api, errorMessage, type GitStatus, type PullList, type PullRequest, type Space } from "./api";
  import { branchLabel, changedLabel, statusText } from "./sidebar";
  import { contextModel, modeEntries, type ModeKey } from "./contextBar";
  import Icon from "./Icon.svelte";

  // The console's helpers panel (agent-state-precision S11) is its own lazy chunk: the status line only draws the
  // button that opens it, and only for the agent that has helpers.
  const loadHelpers = () => import("./Helpers.svelte");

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
    onmode,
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
    onmode?: (m: ModeKey) => void;
    /** What the bar knows: App keeps it for the centre's review tabs ("Cambios 7", "#42"). */
    oncontext?: (c: { changed: number | null; pr: number | null }) => void;
    /** Shows the console again after a blank or blurry screen (App's active terminal); absent on the phone. */
    onredraw?: () => void;
  } = $props();

  let con = $derived(space?.consoles.find((c) => c.id === consoleId) ?? null);
  let agent = $derived(con?.agent ?? null);
  // Subagents and background jobs are Pi's own; another agent has nothing to list.
  let hasHelpers = $derived(!!con && !con.exited && agent?.kind === "pi");
  let helpersOpen = $state(false);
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
  /** Each Vista central pill's glyph, 13 px as artboard 06 draws it. */
  const MODE_ICONS: Record<ModeKey, string> = { terminal: "i-terminal", files: "i-files", changes: "i-diff", history: "i-history", prs: "i-pr" };
  // App keeps what the bar knows for the centre's review tab labels; it hears it once per change, not per render.
  $effect(() => {
    // The Revisión counts (S11, item 10): changed files and how many pull requests are open, never a PR number.
    const c = { changed: changedCount, pr: prs?.length ?? null };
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
    {#if hasHelpers}
      <button class="icon-btn sm" aria-label="Tareas del agente" title="Tareas del agente" onclick={() => (helpersOpen = true)}><Icon name="i-zap" size={16} /></button>
    {/if}
  </div>
{:else}
  <!-- The floating design's context bar (hydro-floating S3): the branch, nothing else. The narrow desktop adds the
       Vista central selector on the same one line; the activity and the agent live in the tab and the banner. -->
  <div class="cs" class:tight class:narrow role="group" aria-label="Contexto de la consola" title={space ? `${machine ? `${machine} › ` : ""}${space.name}` : undefined}>
    {#if space}
      <!-- Where first, as "machine › project" with the project in the primary colour, then its branch: the fork keeps this
           heading, which upstream's floating design left to the tooltip and the tab. -->
      <span class="where" title={space.cwd}>{#if machine}<span class="mach">{machine} ›</span>{/if}<b class="proj">{space.name}</b></span>
    {/if}
    {#if br.text}
      <span class="brseg" title={br.title}><Icon name="i-branch" size={16} /><span class="t br">{br.text}</span></span>
    {/if}
    <span class="grow"></span>
    {#if hasHelpers}
      <button class="icon-btn sm" aria-label="Tareas del agente" title="Tareas del agente" onclick={() => (helpersOpen = true)}><Icon name="i-zap" size={16} /></button>
    {/if}
    {#if onmode}
      <div class="modes segmented" role="tablist" aria-label="Vista central">
        {#each modes as m (m.key)}
          <button role="tab" aria-selected={mode === m.key} class:on={mode === m.key} onclick={() => onmode?.(m.key)}><Icon name={MODE_ICONS[m.key]} size={13} />{m.label}{#if m.count}<span class="c">{m.count}</span>{/if}</button>
        {/each}
      </div>
    {/if}
    {#if onredraw}
      <button class="icon-btn sm rd" title="Redibujar terminal" aria-label="Redibujar terminal" onclick={onredraw}><Icon name="i-refresh" size={16} /></button>
    {/if}
  </div>
{/if}

{#if helpersOpen && con}
  {#await loadHelpers() then view}
    <view.default token={token} consoleId={con.id} dialog={!phone} onclose={() => (helpersOpen = false)} />
  {:catch e}
    <div class="alert chunk-fail" role="alert">{errorMessage(e)} <button class="btn tonal sm" onclick={() => (helpersOpen = false)}>Cerrar</button></div>
  {/await}
{/if}

<style>
  .cs { display: flex; align-items: center; gap: 6px; height: var(--row); padding: 0 10px; border-bottom: var(--hair); background: transparent; font: var(--t-meta); color: var(--on-surface-variant); white-space: nowrap; overflow: hidden; }
  .brseg { display: inline-flex; align-items: center; gap: 6px; min-width: 0; flex: none; color: var(--on-surface); }
  .brseg > :global(svg) { width: 14px; height: 14px; flex: none; color: var(--outline); }
  .grow { flex: 1; }
  .t { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .br { max-width: 24ch; color: var(--on-surface); font: 12px/16px var(--mono); }
  .brseg .t.br { max-width: 24ch; }
  .where { flex: none; display: inline-flex; align-items: baseline; gap: 0.5ch; min-width: 0; white-space: nowrap; }
  .mach { display: inline-block; flex: none; max-width: 16ch; overflow: hidden; text-overflow: ellipsis; color: var(--on-surface-variant); }
  .proj { display: inline-block; max-width: 24ch; overflow: hidden; text-overflow: ellipsis; color: var(--primary); font-weight: 600; }
  /* The narrow desktop's Vista central selector (cases 5-6): the app's segmented pill, its segments never shrinking (a
     761 px window cut "Historial" to "His…" and left PRs unreachable), so the strip scrolls instead. */
  .modes { max-width: 100%; overflow-x: auto; overflow-y: hidden; scrollbar-width: none; flex: 0 1 auto; }
  /* The narrow desktop's Vista central selector (cases 5-6) sits on the LEFT, the branch on the RIGHT (item 7). */
  .cs.narrow .modes { order: -1; }
  .cs.narrow .brseg { order: 1; margin-left: auto; }
  .modes button { flex: none; font-size: 12px; white-space: nowrap; }
  .modes button :global(svg) { width: 13px; height: 13px; flex: none; }
  .modes .c { margin-left: 4px; font-family: var(--mono); font-weight: 600; color: var(--waiting); }
  /* Phone: 26 px over the key bar, on the terminal's surface; the branch and the activity share the line. */
  .cs.phone .icon-btn { width: 22px; height: 22px; }
  .cs.phone { height: 26px; gap: 8px; border-bottom: 0; border-top: var(--hair); background: var(--surface-lowest); font-size: 11px; }
  .pbr { display: inline-flex; align-items: center; gap: 4px; flex: none; max-width: 55%; overflow: hidden; color: var(--on-surface); }
  .pbr > :global(svg) { width: 12px; height: 12px; flex: none; color: var(--outline); }
  .pbr .t { max-width: none; }
  .pact { flex: 0 1 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; color: var(--outline); }
  /* The console frame is a size container (App.svelte .viewport): narrow frames cap the branch. */
  @container (max-width: 860px) {
    .br, .brseg .t.br, .proj { max-width: 16ch; }
    .modes button { padding: 0 6px; }
  }
</style>
