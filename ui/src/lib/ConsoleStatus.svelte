<script lang="ts">
  // The console's one-line status above the terminal (artboard design/hydro-compact/01 and 06): branch and changed
  // files, the console's agent (state as dot + text), what it reported and how long ago, whether its hooks report,
  // and machine › project. Only what Hydro knows: no model, context, cost or subagent counts. Lazy, like the drawer.
  // On the phone (`phone`, artboard 03 screen 3) one line over the key bar: branch ±changed, then the activity; the
  // agent and its state are in the top bar.
  import { api, type GitStatus, type Space } from "./api";
  import { agentLook } from "./agentState";
  import { branchLabel, changedLabel, elapsedShort, statusText } from "./sidebar";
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
    onredraw,
  }: {
    token: string;
    space: Space | null;
    consoleId: string;
    machine: string | undefined;
    now: number;
    hooks: typeof import("./hooks") | null;
    phone?: boolean;
    /** Shows the console again after a blank or blurry screen (App's active terminal); absent on the phone. */
    onredraw?: () => void;
  } = $props();

  let con = $derived(space?.consoles.find((c) => c.id === consoleId) ?? null);
  let agent = $derived(con?.agent ?? null);
  /** The space's git status (null: not a repository, or it failed), kept with the space it belongs to. */
  let git = $state<{ id: string; status: GitStatus | null } | null>(null);
  let shown = $derived(space && git?.id === space.id ? git.status : undefined);
  // Fetched for the space on screen, again when its agent changes state (a finished step may have changed files; not
  // on every tool call, which would run git once per call), and every 30 s while the page is visible.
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
  let health = $derived(agent && con && hooks ? hooks.hookHealth(agent, con.id, now) : null);
  let ago = $derived(agent?.activity ? elapsedShort(agent.activity.since, now) : "");
</script>

{#if space && con && phone}
  {@const st = statusText(agent, con, now)}
  <div class="cs phone" role="group" aria-label="Console status">
    {#if br.text}
      <span class="pbr" title={br.title}><Icon name="i-branch" size={16} /><span class="t">{br.text}</span></span>
      {#if changed}<span class="chg" title={changed.title}>{changed.text}</span>{/if}
    {/if}
    <span class="grow"></span>
    <span class="pact" title={st.title}>{st.text}</span>
  </div>
{:else if space && con}
  <div class="cs" role="group" aria-label="Console status">
    {#if br.text}
      <span class="seg" title={br.title}><Icon name="i-branch" size={16} /><span class="t br">{br.text}</span>{#if changed}<span class="chg" title={changed.title}>{changed.text}</span>{/if}</span>
    {/if}
    <span class="seg who">
      {#if agent}
        <AgentIcon kind={agent.kind} label={agent.label} size={16} /><span class="t">{agent.label}</span><span class="dot {agent.state}"></span><span class="state {agent.state}">{agentLook(agent.state).label}</span>
      {:else}
        <Icon name="i-terminal" size={16} /><span class="t">{con.title}</span>{#if con.exited}<span class="state">exited</span>{/if}
      {/if}
      {#if con.wsl}<span class="wsl" title="Runs in WSL {con.wsl}">WSL</span>{/if}
    </span>
    {#if agent?.activity}
      <span class="seg act" title={agent.activity.text}><span class="t">{agent.activity.text}{ago ? ` · ${ago}` : ""}</span></span>
    {/if}
    <span class="grow"></span>
    {#if health === "reporting" || health === "silent"}
      <span class="seg hk" title={hooks?.hookTip(health)}>{#if health === "reporting"}<span class="ok">✓</span> hooks reporting{:else}hooks not reporting{/if}</span>
    {/if}
    <span class="seg where" title={space.cwd}><span class="t">{machine ? `${machine} › ` : ""}<b>{space.name}</b></span></span>
    {#if onredraw}
      <button class="icon-btn sm rd" title="Redraw terminal" aria-label="Redraw terminal" onclick={onredraw}><Icon name="i-refresh" size={16} /></button>
    {/if}
  </div>
{/if}

<style>
  .cs { display: flex; align-items: center; height: var(--status); padding: 0 10px; border-bottom: var(--hair); font: 11.5px/14px var(--mono); color: var(--on-surface-variant); white-space: nowrap; overflow: hidden; }
  /* Segments split by hairlines: only the activity gives way; long names are capped with an ellipsis. */
  .seg { display: inline-flex; align-items: center; gap: 6px; min-width: 0; height: 14px; padding: 0 10px; border-left: var(--hair); flex: none; overflow: hidden; }
  .seg:first-child { padding-left: 0; border-left: 0; }
  .grow { flex: 1; }
  .seg > :global(svg), .seg :global(.agent-ring svg) { width: 12px; height: 12px; flex: none; }
  .seg > :global(svg) { color: var(--outline); }
  .t { min-width: 0; max-width: 24ch; overflow: hidden; text-overflow: ellipsis; }
  .br { max-width: 28ch; color: var(--on-surface); }
  .where .t { max-width: 36ch; }
  .chg { color: var(--waiting); flex: none; }
  .act { flex: 0 1000 auto; min-width: 40px; }
  .where { flex: 0 1 auto; }
  .act .t { max-width: none; }
  .state { flex: none; }
  .state.working { color: var(--working); }
  .state.waiting { color: var(--waiting); }
  .dot { width: 6px; height: 6px; }
  .ok { color: var(--done); }
  .hk { flex: none; }
  .where b { font-weight: 600; color: var(--on-surface); }
  .wsl { flex: none; padding: 0 4px; border-radius: var(--r-xs); background: var(--surface-highest); color: var(--on-surface-variant); font: 600 10px/14px var(--font); letter-spacing: 0.04em; }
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
  /* The console frame is a size container (App.svelte .viewport): narrow frames drop the hooks, then the place. */
  @container (max-width: 860px) {
    .hk { display: none; }
    .br { max-width: 16ch; }
  }
  @container (max-width: 560px) { .where { display: none; } }
</style>
