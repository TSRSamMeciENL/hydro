<script lang="ts">
  import { onMount } from "svelte";
  import { api, clearToken, initToken, saveToken, Unauthorized, type Space } from "./lib/api";
  import { bounds, clampWidth, DEFAULTS, dragWidth, keyResize, loadPanelTab, loadWidths, saveWidth, type Side, type View } from "./lib/panels";
  import { nextActive, pruneDismissed, waitingBanner } from "./lib/tabs";
  import Sprite from "./lib/Sprite.svelte";
  import Icon from "./lib/Icon.svelte";
  import AgentIcon from "./lib/AgentIcon.svelte";
  // Review modes load on first use, so opening a console only downloads the terminal.
  const loadFiles = () => import("./lib/Files.svelte");
  const loadChanges = () => import("./lib/Changes.svelte");
  const loadPulls = () => import("./lib/Pulls.svelte");
  const loadHistory = () => import("./lib/History.svelte");
  const views: [View, string, string][] = [
    ["files", "Files", "i-files"],
    ["changes", "Changes", "i-diff"],
    ["history", "History", "i-history"],
    ["prs", "PRs", "i-pr"],
  ];
  const loaders = { files: loadFiles, changes: loadChanges, history: loadHistory, prs: loadPulls };
  const loadProcesses = () => import("./lib/Processes.svelte");
  const loadNewSpace = () => import("./lib/NewSpace.svelte");
  import Terminal from "./lib/Terminal.svelte";

  let token = $state<string | null>(initToken());
  let tokenInput = $state("");
  let spaces = $state<Space[]>([]);
  let activeSpaceId = $state<string | null>(null);
  let activeConsoleId = $state<string | null>(null);
  let error = $state<string | null>(null);
  let drawerOpen = $state(false);
  let creating = $state(false);
  let terminal = $state<ReturnType<typeof Terminal> | null>(null);
  /** Phones and narrow windows: one view at a time. */
  let mode = $state<"terminal" | View>("terminal");
  /** What the center shows instead of the console. */
  let page = $state<"console" | "processes" | "settings">("console");
  /** Consoles whose "needs a decision" banner was closed; it comes back once the agent works again. */
  let dismissed = $state(new Set<string>());

  /** Wide windows: the drawer, the console and the review panel side by side, both side panels always open. */
  const wideQuery = matchMedia("(min-width: 1000px)");
  const narrowQuery = matchMedia("(max-width: 760px)");
  let wide = $state(wideQuery.matches);
  let narrowScreen = $state(narrowQuery.matches);
  wideQuery.addEventListener("change", (e) => (wide = e.matches));
  narrowQuery.addEventListener("change", (e) => (narrowScreen = e.matches));
  let panel = $state<View>(loadPanelTab(localStorage));
  let panelMax = $state(false);

  /** Widths as the user left them; what is shown is clamped to the current window. */
  let widths = $state(loadWidths(localStorage));
  let viewport = $state(window.innerWidth);
  let leftWidth = $derived(clampWidth("left", widths.left, viewport, bounds("right", viewport, 0).min));
  let rightWidth = $derived(clampWidth("right", widths.right, viewport, leftWidth));
  let dragging = $state<Side | null>(null);
  const shown = (side: Side) => (side === "left" ? leftWidth : rightWidth);
  const boundsOf = (side: Side) => bounds(side, viewport, side === "left" ? rightWidth : leftWidth);

  function setWidth(side: Side, width: number) {
    widths[side] = clampWidth(side, width, viewport, side === "left" ? rightWidth : leftWidth);
  }

  function startResize(side: Side, e: PointerEvent) {
    e.preventDefault();
    const startX = e.clientX;
    const startWidth = shown(side);
    dragging = side;
    const move = (ev: PointerEvent) => setWidth(side, dragWidth(side, startWidth, startX, ev.clientX));
    const up = () => {
      window.removeEventListener("pointermove", move);
      dragging = null;
      saveWidth(localStorage, side, widths[side]);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up, { once: true });
  }

  function resizeKey(side: Side, e: KeyboardEvent) {
    const next = keyResize(side, shown(side), e.key, e.shiftKey, boundsOf(side));
    if (next === null) return;
    e.preventDefault();
    setWidth(side, next);
    saveWidth(localStorage, side, widths[side]);
  }

  function resetWidths() {
    for (const side of ["left", "right"] as const) {
      widths[side] = DEFAULTS[side];
      saveWidth(localStorage, side, DEFAULTS[side]);
    }
  }

  function openView(v: View) {
    if (wide) {
      panel = v;
      localStorage.setItem("hydro.panel", v);
    } else {
      mode = v;
    }
  }

  function openConsole(spaceId: string, consoleId: string) {
    activeSpaceId = spaceId;
    activeConsoleId = consoleId;
    mode = "terminal";
    page = "console";
    creating = false;
  }
  const touch = matchMedia("(pointer: coarse)").matches;

  let activeSpace = $derived(spaces.find((s) => s.id === activeSpaceId) ?? null);
  let onConsole = $derived(page === "console" && !creating);
  let banner = $derived(onConsole && (wide || mode === "terminal") ? waitingBanner(activeSpace, activeConsoleId, dismissed) : null);
  const agentsOf = (s: Space) => s.consoles.filter((c) => c.agent);
  const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;
  /** Every agent in every space, the ones waiting for you first. */
  let allAgents = $derived(
    spaces
      .flatMap((s) => s.consoles.filter((c) => c.agent).map((c) => ({ space: s, console: c, agent: c.agent! })))
      .sort((a, b) => (a.agent.state === b.agent.state ? 0 : a.agent.state === "waiting" ? -1 : 1)),
  );
  let waitingCount = $derived(spaces.reduce((n, s) => n + s.consoles.filter((c) => c.agent?.state === "waiting").length, 0));

  // Agents waiting for you show up in the browser tab title.
  $effect(() => {
    document.title = waitingCount ? `(${waitingCount}) Hydro` : "Hydro";
  });

  async function call<T>(method: string, path: string, body?: unknown): Promise<T | undefined> {
    if (!token) return;
    try {
      error = null;
      return await api<T>(token, method, path, body);
    } catch (e) {
      if (e instanceof Unauthorized) {
        clearToken();
        token = null;
      } else {
        error = (e as Error).message;
      }
    }
  }

  async function refresh() {
    const list = await call<Space[]>("GET", "/spaces");
    if (!list) return;
    spaces = list;
    dismissed = pruneDismissed(dismissed, list);
    if (!spaces.some((s) => s.id === activeSpaceId)) activeSpaceId = spaces[0]?.id ?? null;
    const consoles = activeSpace?.consoles ?? [];
    if (!consoles.some((c) => c.id === activeConsoleId)) activeConsoleId = consoles.at(-1)?.id ?? null;
  }

  function selectSpace(id: string) {
    page = "console";
    creating = false;
    activeSpaceId = id;
    activeConsoleId = spaces.find((s) => s.id === id)?.consoles.at(-1)?.id ?? null;
    drawerOpen = false;
  }

  function openPage(p: "processes" | "settings") {
    page = page === p ? "console" : p;
    creating = false;
    drawerOpen = false;
  }

  async function spaceCreated(space: Space) {
    creating = false;
    await refresh();
    selectSpace(space.id);
  }

  async function deleteSpace(space: Space) {
    if (!confirm(`Delete space "${space.name}" and close its ${space.consoles.length} console(s)?`)) return;
    await call("DELETE", `/spaces/${space.id}`);
    await refresh();
  }

  async function newConsole() {
    if (!activeSpaceId) return;
    const c = await call<{ id: string }>("POST", `/spaces/${activeSpaceId}/consoles`, {});
    await refresh();
    if (c) activeConsoleId = c.id;
  }

  async function closeConsole(id: string) {
    const ids = activeSpace?.consoles.map((c) => c.id) ?? [];
    activeConsoleId = nextActive(ids, id, activeConsoleId);
    await call("DELETE", `/consoles/${id}`);
    await refresh();
  }

  function dismissBanner(id: string) {
    dismissed = new Set([...dismissed, id]);
  }

  function login(ev: SubmitEvent) {
    ev.preventDefault();
    saveToken(tokenInput.trim());
    token = tokenInput.trim();
    tokenInput = "";
    refresh();
  }

  function disconnect() {
    if (!confirm("Forget the token on this device? You will need the URL printed by hydrod to connect again.")) return;
    clearToken();
    token = null;
    page = "console";
  }

  const keys: [string, string][] = [
    ["Esc", "\x1b"],
    ["Tab", "\t"],
    ["^C", "\x03"],
    ["^D", "\x04"],
    ["⌫", "\x7f"],
    ["↵", "\r"],
    ["↑", "\x1b[A"],
    ["↓", "\x1b[B"],
    ["←", "\x1b[D"],
    ["→", "\x1b[C"],
  ];

  onMount(() => {
    refresh();
    const timer = setInterval(refresh, 2500);
    const onResize = () => (viewport = window.innerWidth);
    window.addEventListener("resize", onResize);
    return () => {
      clearInterval(timer);
      window.removeEventListener("resize", onResize);
    };
  });
</script>

<Sprite />
{#if !token}
  <main class="login">
    <form onsubmit={login}>
      <h1 class="title-l"><span class="logo"><Icon name="i-terminal" size={18} /></span>Hydro</h1>
      <p>Open the URL printed by <code>hydrod</code>, or paste its token.</p>
      <input type="password" placeholder="token" bind:value={tokenInput} autocomplete="off" />
      <button class="btn filled" type="submit" disabled={!tokenInput.trim()}>Connect</button>
    </form>
  </main>
{:else}
  <div class="shell" class:wide class:drawer-open={drawerOpen} class:dragging={dragging !== null}>
    <nav class="drawer" aria-label="Spaces and agents" style:width={wide ? `${leftWidth}px` : null}>
      <div class="brand">
        <span class="logo"><Icon name="i-terminal" size={18} /></span>
        <span class="title-m">Hydro</span>
        <span class="conn" title={error ? `Error: ${error}` : "Connected"}><span class="dot {error ? 'error' : 'done'}"></span>{location.hostname}</span>
      </div>
      <button class="btn tonal new" onclick={() => { creating = true; page = "console"; drawerOpen = false; }}>
        <Icon name="i-add" size={18} />Open project
      </button>
      <div class="section label-s on-variant">SPACES</div>
      <ul class="spaces">
        {#each spaces as space (space.id)}
          <li>
            <button class="nav-item" class:active={space.id === activeSpaceId && page === "console" && !creating} onclick={() => selectSpace(space.id)} title={space.cwd}>
              <Icon name="f-git" size={24} />
              <span class="text"><b>{space.name}</b><span>{plural(space.consoles.length, "console")}</span></span>
              <span class="stack">
                {#each agentsOf(space) as c (c.id)}<AgentIcon kind={c.agent!.kind} label={c.agent!.label} state={c.agent!.state} />{/each}
              </span>
            </button>
            <button class="icon-btn sm del" title="Delete space" aria-label="Delete space {space.name}" onclick={() => deleteSpace(space)}><Icon name="i-close" size={16} /></button>
          </li>
        {:else}
          <li class="empty">No spaces yet. Open a project folder to start.</li>
        {/each}
      </ul>
      <div class="divider"></div>
      <div class="section label-s on-variant">AGENTS{allAgents.length ? ` · ${allAgents.length}` : ""}</div>
      <div class="agents">
        {#each allAgents as a (a.console.id)}
          <button
            class="nav-item compact"
            class:active={a.console.id === activeConsoleId && onConsole}
            onclick={() => { openConsole(a.space.id, a.console.id); drawerOpen = false; }}
            title="{a.agent.label} in {a.space.name} / {a.console.title}"
          >
            <AgentIcon kind={a.agent.kind} label={a.agent.label} state={a.agent.state} size={24} />
            <span class="text"><b>{a.agent.label}</b><span>{a.space.name} · {a.console.title}</span></span>
            <span class="chip status {a.agent.state}"><span class="dot {a.agent.state}"></span>{a.agent.state === "waiting" ? "Needs you" : "Working"}</span>
          </button>
        {:else}
          <p class="hint">Agents you start in a Hydro console (gentle-shell, claude, codex…) show up here.</p>
        {/each}
      </div>
      <div class="bottom">
        <div class="divider"></div>
        <button class="nav-item compact" class:active={page === "processes"} onclick={() => openPage("processes")}>
          <Icon name="i-cpu" />
          <span class="text"><b>Processes</b><span>{plural(spaces.reduce((n, s) => n + s.consoles.length, 0), "console")}</span></span>
        </button>
        <button class="nav-item compact" class:active={page === "settings"} onclick={() => openPage("settings")}>
          <Icon name="i-tune" />
          <span class="text"><b>Settings</b><span>Panels, connection</span></span>
        </button>
      </div>
    </nav>
    {#if wide}
      {@render handle("left", "Resize spaces panel")}
    {/if}
    <button class="scrim" aria-label="Close menu" onclick={() => (drawerOpen = false)}></button>

    <section class="main" class:hidden={wide && panelMax}>
      <header class="appbar">
        <button class="icon-btn menu" aria-label="Spaces" onclick={() => (drawerOpen = !drawerOpen)}><Icon name="i-more" /></button>
        {#if activeSpace}
          <span class="title-m name">{activeSpace.name}</span>
          <span class="chip path" title={activeSpace.cwd}><Icon name="i-folder" size={16} /><span>{activeSpace.cwd}</span></span>
        {:else}
          <span class="title-m name">Hydro</span>
        {/if}
        <span class="grow"></span>
        {#if activeSpace && !wide && onConsole}
          <div class="segmented modes">
            <button class:on={mode === "terminal"} onclick={() => (mode = "terminal")}>Terminal</button>
            {#each views as [v, label]}
              <button class:on={mode === v} onclick={() => openView(v)}>{label}</button>
            {/each}
          </div>
        {/if}
      </header>
      {#if activeSpace && onConsole && (wide || mode === "terminal")}
        <div class="tabs" role="tablist" aria-label="Consoles">
          {#each activeSpace.consoles as c (c.id)}
            <div class="tab" class:active={c.id === activeConsoleId} class:exited={c.exited}>
              <button
                role="tab"
                aria-selected={c.id === activeConsoleId}
                onclick={() => (activeConsoleId = c.id)}
                title={c.agent ? `${c.agent.label}: ${c.agent.state === "working" ? "working" : "waiting for you"}` : c.title}
              >
                {#if c.agent}
                  <AgentIcon kind={c.agent.kind} label={c.agent.label} state={c.agent.state} />{c.agent.label}<span class="sub label-m">{c.title}</span>
                {:else}
                  <Icon name="i-terminal" size={18} />{c.title}
                {/if}
              </button>
              <button class="x" title="Close console" aria-label="Close {c.title}" onclick={() => closeConsole(c.id)}><Icon name="i-close" size={16} /></button>
            </div>
          {/each}
          <button class="icon-btn" title="New console" aria-label="New console" onclick={newConsole}><Icon name="i-add" /></button>
        </div>
      {/if}
      {#if error}<div class="error">{error}</div>{/if}
      {#if banner}
        <div class="banner" role="status">
          <AgentIcon kind={banner.agent.kind} label={banner.agent.label} size={24} />
          <span class="msg"><b>{banner.agent.label} needs a decision</b> · {banner.active ? "it is waiting for your reply" : banner.console.title}</span>
          {#if banner.active}
            {#if wide}<button class="btn text sm" onclick={() => openView("changes")}>Show diff</button>{/if}
            <button class="btn filled sm reply" onclick={() => terminal?.focus()}>Reply</button>
          {:else}
            <button class="btn filled sm reply" onclick={() => (activeConsoleId = banner!.console.id)}>Open</button>
          {/if}
          <button class="icon-btn sm" title="Dismiss" aria-label="Dismiss" onclick={() => dismissBanner(banner!.console.id)}><Icon name="i-close" size={16} /></button>
        </div>
      {/if}
      <div class="viewport" class:card={wide && onConsole && !!activeConsoleId}>
        {#if creating}
          {#await loadNewSpace() then view}
            <view.default {token} oncreated={spaceCreated} oncancel={() => (creating = false)} />
          {/await}
        {:else if page === "processes"}
          {#await loadProcesses() then view}
            <view.default {token} onopen={openConsole} onchange={refresh} />
          {/await}
        {:else if page === "settings"}
          <div class="settings">
            <h2 class="title-l">Settings</h2>
            <div class="setting">
              <span class="text"><b>Side panels</b><span>Spaces {leftWidth} px · review {rightWidth} px, saved on this device</span></span>
              <button class="btn outlined sm" onclick={resetWidths}>Reset sizes</button>
            </div>
            <div class="setting">
              <span class="text"><b>Connection</b><span>{location.host}</span></span>
              <button class="btn outlined sm" onclick={disconnect}>Disconnect</button>
            </div>
          </div>
        {:else if activeSpace && !wide && mode !== "terminal"}
          {#await loaders[mode]()}
            <div class="placeholder">Loading…</div>
          {:then view}
            <view.default {token} space={activeSpace} compact={narrowScreen} />
          {/await}
        {:else if activeConsoleId}
          {#key activeConsoleId}
            <Terminal bind:this={terminal} {token} consoleId={activeConsoleId} />
          {/key}
        {:else if activeSpace}
          <div class="placeholder"><button class="btn tonal" onclick={newConsole}><Icon name="i-add" size={18} />Open a console in {activeSpace.name}</button></div>
        {:else}
          <div class="placeholder"><button class="btn tonal" onclick={() => (creating = true)}><Icon name="i-add" size={18} />Open a project folder</button></div>
        {/if}
      </div>
      {#if activeConsoleId && onConsole && (wide || mode === "terminal")}
        <div class="keys">
          <!-- pointerdown default would move focus off the keyboard field and close the keyboard. -->
          {#if touch}<button class="kbd" onpointerdown={(e) => e.preventDefault()} onclick={() => terminal?.toggleKeyboard()} title="Keyboard" aria-label="Keyboard"><Icon name="i-keyboard" size={18} /></button>{/if}
          {#each keys as [label, seq]}
            <button onpointerdown={(e) => e.preventDefault()} onclick={() => terminal?.sendKey(seq)}>{label}</button>
          {/each}
        </div>
      {/if}
    </section>

    {#if wide}
      {#if !panelMax}{@render handle("right", "Resize review panel")}{/if}
      <aside class="panel" class:max={panelMax} aria-label="Review" style:width={panelMax ? null : `${rightWidth}px`}>
        <div class="ptabs" role="tablist" aria-label="Review">
          {#each views as [v, label, icon]}
            <button class="ptab" class:on={panel === v} role="tab" aria-selected={panel === v} onclick={() => openView(v)}>
              <span class="pill"><Icon name={icon} /></span>{label}
            </button>
          {/each}
          <span class="grow"></span>
          <button class="icon-btn" title={panelMax ? "Restore" : "Maximize"} aria-label={panelMax ? "Restore panel" : "Maximize panel"} onclick={() => (panelMax = !panelMax)}><Icon name="i-expand" /></button>
        </div>
        <div class="panel-body">
          {#if activeSpace}
            {#key panel}
              {#await loaders[panel]()}
                <div class="placeholder">Loading…</div>
              {:then view}
                <view.default {token} space={activeSpace} compact={!panelMax && rightWidth < 760} />
              {/await}
            {/key}
          {:else}
            <div class="placeholder">Open a project to review its files and changes here.</div>
          {/if}
        </div>
      </aside>
    {/if}
  </div>
{/if}

{#snippet handle(side: Side, label: string)}
  {@const b = boundsOf(side)}
  <!-- A focusable separator with a value is a widget (WAI-ARIA window splitter), so it takes keys and the pointer. -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div
    class="handle"
    class:hot={dragging === side}
    role="separator"
    aria-orientation="vertical"
    aria-label={label}
    aria-valuenow={shown(side)}
    aria-valuemin={b.min}
    aria-valuemax={b.max}
    tabindex="0"
    onpointerdown={(e) => startResize(side, e)}
    onkeydown={(e) => resizeKey(side, e)}
  >
    {#if dragging === side}<span class="tip {side}">↔ {shown(side)} px · saved on release</span>{/if}
  </div>
{/snippet}

<style>
  .shell { display: flex; height: 100dvh; background: var(--surface); }
  .shell.dragging { cursor: col-resize; user-select: none; }
  .logo { width: 32px; height: 32px; border-radius: 10px; background: var(--primary-container); color: var(--on-primary-container); display: grid; place-items: center; flex: none; }

  /* Navigation drawer */
  .drawer { width: 260px; flex-shrink: 0; background: var(--surface-low); display: flex; flex-direction: column; gap: 4px; padding: 12px; min-height: 0; overflow: hidden; }
  .brand { display: flex; align-items: center; gap: 10px; padding: 4px 8px 8px; }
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
  .hint { margin: 0 16px 6px; font-size: 12px; color: var(--on-surface-variant); line-height: 1.4; }
  .bottom { margin-top: auto; flex: none; }
  .scrim { display: none; }

  /* Resize handles */
  .handle { position: relative; width: 6px; flex-shrink: 0; cursor: col-resize; display: grid; place-items: center; touch-action: none; }
  .handle::before { content: ""; width: 2px; height: 100%; background: var(--outline-variant); }
  .handle::after { content: ""; position: absolute; top: 50%; width: 4px; height: 32px; margin-top: -16px; border-radius: 2px; background: var(--outline); }
  .handle:hover::before, .handle:hover::after, .handle.hot::before, .handle.hot::after, .handle:focus-visible::before, .handle:focus-visible::after { background: var(--primary); }
  .handle:focus-visible { outline: none; }
  .tip { position: absolute; top: 50%; left: 12px; margin-top: -18px; white-space: nowrap; padding: 6px 10px; border-radius: var(--r-xs); background: var(--surface-highest); color: var(--on-surface); font-size: 12px; box-shadow: 0 2px 6px rgba(0, 0, 0, 0.4); z-index: 5; pointer-events: none; }
  .tip.right { left: auto; right: 12px; }

  /* Center */
  .main { display: flex; flex-direction: column; min-width: 0; min-height: 0; flex: 1; }
  .main.hidden { display: none; }
  .appbar { display: flex; align-items: center; gap: 8px; min-height: 56px; padding: 0 8px 0 20px; min-width: 0; }
  .appbar .name { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; flex-shrink: 0; max-width: 40%; }
  .appbar .path { overflow: hidden; flex-shrink: 1; }
  .appbar .path span { overflow: hidden; text-overflow: ellipsis; }
  .appbar .menu { display: none; }
  .grow { flex: 1; }
  .modes { flex-shrink: 1; min-width: 0; overflow-x: auto; }
  .modes button { padding: 0 10px; white-space: nowrap; }
  .tabs { display: flex; align-items: flex-end; gap: 4px; padding: 0 12px; border-bottom: 1px solid var(--outline-variant); overflow-x: auto; flex: none; }
  .tab { display: flex; align-items: center; position: relative; flex-shrink: 0; }
  .tab > button[role="tab"] { display: flex; align-items: center; gap: 8px; height: 44px; padding: 0 4px 0 14px; background: transparent; color: var(--on-surface-variant); font-weight: 500; border-radius: 0; }
  .tab .sub { color: var(--on-surface-variant); }
  .tab.active > button[role="tab"] { color: var(--primary); }
  .tab.active::after { content: ""; position: absolute; left: 10px; right: 10px; bottom: 0; height: 3px; border-radius: 3px 3px 0 0; background: var(--primary); pointer-events: none; }
  .tab.exited > button[role="tab"] { text-decoration: line-through; }
  .tab .x { width: 24px; height: 24px; padding: 0; margin-right: 8px; display: grid; place-items: center; border-radius: 50%; background: transparent; color: var(--on-surface-variant); }
  .error { background: #3a1d26; color: var(--error); padding: 6px 12px; margin: 8px 16px 0; border-radius: var(--r-sm); }
  .banner { display: flex; align-items: center; gap: 12px; margin: 12px 16px 0; padding: 8px 8px 8px 16px; border-radius: var(--r-md); background: var(--waiting-container); color: var(--on-waiting-container); flex: none; }
  .banner .msg { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .banner .btn.text { color: var(--waiting); }
  .banner .reply { background: var(--waiting); color: #2a1800; }
  .banner .icon-btn { color: var(--on-waiting-container); }
  .viewport { position: relative; flex: 1; min-height: 0; container-type: inline-size; }
  .viewport.card { margin: 12px 16px 12px; border-radius: var(--r-md); background: var(--surface-lowest); overflow: hidden; }
  .settings { max-width: 640px; padding: 24px; display: flex; flex-direction: column; gap: 12px; }
  .settings h2 { margin: 0 0 8px; }
  .setting { display: flex; align-items: center; gap: 16px; padding: 12px 16px; border-radius: var(--r-md); background: var(--surface-container); }
  .setting .text { flex: 1; display: flex; flex-direction: column; min-width: 0; }
  .setting .text b { font-weight: 500; }
  .setting .text span { font-size: 12px; color: var(--on-surface-variant); }
  .keys { display: none; gap: 4px; padding: 4px 6px calc(4px + env(safe-area-inset-bottom)); border-top: 1px solid var(--outline-variant); overflow-x: auto; flex: none; }
  .keys button { flex: 1 0 auto; padding: 8px 10px; border-radius: var(--r-sm); background: var(--surface-container); }
  .keys .kbd { color: var(--primary); display: grid; place-items: center; }

  /* Review panel */
  .panel { display: flex; flex-direction: column; min-height: 0; min-width: 0; flex-shrink: 0; background: var(--surface-low); border-left: 1px solid var(--outline-variant); }
  .panel.max { flex: 1; border-left: 0; }
  .ptabs { display: flex; align-items: center; gap: 2px; padding: 8px 8px 0; flex: none; }
  .ptab { display: flex; flex-direction: column; align-items: center; gap: 2px; width: 72px; padding: 4px 0 8px; border-radius: var(--r-md); background: transparent; color: var(--on-surface-variant); font-size: 12px; font-weight: 500; }
  .ptab:hover { box-shadow: none; }
  .ptab .pill { width: 56px; height: 30px; border-radius: 15px; display: grid; place-items: center; }
  .ptab:hover .pill { background: var(--hover); }
  .ptab.on { color: var(--on-surface); }
  .ptab.on .pill { background: var(--secondary-container); color: var(--on-secondary-container); }
  .panel-body { flex: 1; min-height: 0; position: relative; container-type: inline-size; }

  /* Windows narrower than the three columns: the drawer stays, review views replace the console. */
  @media (max-width: 999px) {
    .drawer { width: 240px; padding: 8px; }
    .nav-item { min-height: 48px; }
  }
  @media (max-width: 700px) {
    .drawer { position: fixed; inset: 0 auto 0 0; width: 80vw; max-width: 300px; z-index: 20; transform: translateX(-100%); transition: transform 0.2s; }
    .drawer-open .drawer { transform: none; }
    .drawer-open .scrim { display: block; position: fixed; inset: 0; z-index: 10; background: #0008; border-radius: 0; }
    .appbar { padding: 0 6px; gap: 4px; min-height: 48px; }
    .appbar .menu { display: inline-grid; }
    .appbar .path { display: none; }
    .appbar .name { max-width: none; flex-shrink: 1; }
    .tabs { padding: 0 4px; }
    .tab > button[role="tab"] { height: 40px; padding-left: 10px; }
    .tab .sub { display: none; }
    .banner { margin: 8px 8px 0; }
    .keys { display: flex; }
  }
  @media (pointer: coarse) { .keys { display: flex; } }
</style>
