<script lang="ts">
  import { onMount } from "svelte";
  import { api, clearToken, initToken, saveToken, Unauthorized, type Space } from "./lib/api";
  // Review modes load on first use, so opening a console only downloads the terminal.
  const loadFiles = () => import("./lib/Files.svelte");
  const loadChanges = () => import("./lib/Changes.svelte");
  const loadPulls = () => import("./lib/Pulls.svelte");
  const loadHistory = () => import("./lib/History.svelte");
  type View = "files" | "changes" | "history" | "prs";
  const views: [View, string][] = [
    ["files", "Files"],
    ["changes", "Changes"],
    ["history", "History"],
    ["prs", "PRs"],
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
  let showProcesses = $state(false);

  /** Wide windows: the console stays in the center and review views open in a panel on the right. */
  const wideQuery = matchMedia("(min-width: 1000px)");
  const narrowQuery = matchMedia("(max-width: 760px)");
  let wide = $state(wideQuery.matches);
  let narrowScreen = $state(narrowQuery.matches);
  wideQuery.addEventListener("change", (e) => (wide = e.matches));
  narrowQuery.addEventListener("change", (e) => (narrowScreen = e.matches));
  let panel = $state<View | null>((localStorage.getItem("hydro.panel") as View | null) || null);
  let panelWidth = $state(Number(localStorage.getItem("hydro.panelWidth")) || 560);
  let panelMax = $state(false);

  function openView(v: View) {
    if (wide) {
      panel = panel === v ? null : v;
      localStorage.setItem("hydro.panel", panel ?? "");
      if (!panel) panelMax = false;
    } else {
      mode = v;
    }
  }

  function startResize(e: PointerEvent) {
    e.preventDefault();
    const startX = e.clientX;
    const startWidth = panelWidth;
    const move = (ev: PointerEvent) => {
      panelWidth = Math.round(Math.min(Math.max(startWidth + startX - ev.clientX, 320), window.innerWidth - 520));
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      localStorage.setItem("hydro.panelWidth", String(panelWidth));
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up, { once: true });
  }

  function openConsole(spaceId: string, consoleId: string) {
    activeSpaceId = spaceId;
    activeConsoleId = consoleId;
    mode = "terminal";
    showProcesses = false;
  }
  const touch = matchMedia("(pointer: coarse)").matches;

  let activeSpace = $derived(spaces.find((s) => s.id === activeSpaceId) ?? null);
  let showPanel = $derived(wide && panel !== null && activeSpace !== null && !creating && !showProcesses);
  const agentsOf = (s: Space) => s.consoles.filter((c) => c.agent);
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
    if (!spaces.some((s) => s.id === activeSpaceId)) activeSpaceId = spaces[0]?.id ?? null;
    const consoles = activeSpace?.consoles ?? [];
    if (!consoles.some((c) => c.id === activeConsoleId)) activeConsoleId = consoles.at(-1)?.id ?? null;
  }

  function selectSpace(id: string) {
    showProcesses = false;
    creating = false;
    activeSpaceId = id;
    activeConsoleId = spaces.find((s) => s.id === id)?.consoles.at(-1)?.id ?? null;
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
    await call("DELETE", `/consoles/${id}`);
    await refresh();
  }

  function login(ev: SubmitEvent) {
    ev.preventDefault();
    saveToken(tokenInput.trim());
    token = tokenInput.trim();
    tokenInput = "";
    refresh();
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
    return () => clearInterval(timer);
  });
</script>

{#if !token}
  <main class="login">
    <form onsubmit={login}>
      <h1>Hydro</h1>
      <p>Open the URL printed by <code>hydrod</code>, or paste its token.</p>
      <input type="password" placeholder="token" bind:value={tokenInput} autocomplete="off" />
      <button type="submit" disabled={!tokenInput.trim()}>Connect</button>
    </form>
  </main>
{:else}
  <div class="shell" class:drawer-open={drawerOpen}>
    <aside>
      <header>
        <span class="brand">Hydro</span>
        <button class="ghost" title="New space" onclick={() => { creating = true; showProcesses = false; drawerOpen = false; }}>+</button>
      </header>
      <ul>
        {#each spaces as space (space.id)}
          <li class:active={space.id === activeSpaceId}>
            <button class="space" onclick={() => selectSpace(space.id)} title={space.cwd}>
              <span class="name">{space.name}</span>
              {#if agentsOf(space).length}
                <span class="agents">
                  {#each agentsOf(space) as c (c.id)}<span class="dot {c.agent?.state}" title="{c.agent?.label}: {c.agent?.state}"></span>{/each}
                </span>
              {:else}
                <span class="count">{space.consoles.length}</span>
              {/if}
            </button>
            <button class="ghost danger" title="Delete space" onclick={() => deleteSpace(space)}>×</button>
          </li>
        {:else}
          <li class="empty">No spaces yet. Create one with +.</li>
        {/each}
      </ul>
      <section class="agents-panel">
        <h3>Agents <span>{allAgents.length || ""}</span></h3>
        {#each allAgents as a (a.console.id)}
          <button
            class="agent-row"
            class:active={a.console.id === activeConsoleId && !showProcesses}
            onclick={() => { openConsole(a.space.id, a.console.id); drawerOpen = false; }}
            title="{a.agent.label} in {a.space.name} / {a.console.title}"
          >
            <span class="dot {a.agent.state}"></span>
            <span class="who"><b>{a.agent.label}</b> <span class="where">{a.space.name} · {a.console.title}</span></span>
            <span class="st {a.agent.state}">{a.agent.state === "waiting" ? "waiting" : "working"}</span>
          </button>
        {:else}
          <p class="hint">Agents you start in a Hydro console (gentle-shell, claude, codex…) show up here.</p>
        {/each}
      </section>
      <button class="procs-btn" class:on={showProcesses} onclick={() => { showProcesses = !showProcesses; drawerOpen = false; }}>
        ⚙ Processes
      </button>
    </aside>
    <button class="scrim" aria-label="Close menu" onclick={() => (drawerOpen = false)}></button>

    <section class="main" class:hidden={showPanel && panelMax}>
      <nav class="tabs">
        <button class="ghost menu" aria-label="Spaces" onclick={() => (drawerOpen = !drawerOpen)}>☰</button>
        {#if activeSpace}
          <div class="modes">
            {#if !wide}<button class:on={mode === "terminal"} onclick={() => (mode = "terminal")}>Terminal</button>{/if}
            {#each views as [v, label]}
              <button class:on={wide ? showPanel && panel === v : mode === v} onclick={() => openView(v)}>{label}</button>
            {/each}
          </div>
        {/if}
        {#if activeSpace && (wide || mode === "terminal")}
          {#each activeSpace.consoles as c (c.id)}
            <div class="tab" class:active={c.id === activeConsoleId} class:exited={c.exited}>
              <button onclick={() => (activeConsoleId = c.id)} title={c.agent ? `${c.agent.label}: ${c.agent.state === "working" ? "working" : "waiting for you"}` : c.title}>
                {#if c.agent}<span class="dot {c.agent.state}"></span><b class="agent">{c.agent.label}</b>{/if}{c.title}
              </button>
              <button class="ghost" title="Close console" onclick={() => closeConsole(c.id)}>×</button>
            </div>
          {/each}
          <button class="ghost" title="New console" onclick={newConsole}>+</button>
        {/if}
      </nav>
      {#if error}<div class="error">{error}</div>{/if}
      <div class="viewport">
        {#if creating}
          {#await loadNewSpace() then view}
            <view.default {token} oncreated={spaceCreated} oncancel={() => (creating = false)} />
          {/await}
        {:else if showProcesses}
          {#await loadProcesses() then view}
            <view.default {token} onopen={openConsole} onchange={refresh} />
          {/await}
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
          <div class="placeholder"><button onclick={newConsole}>Open a console in {activeSpace.name}</button></div>
        {:else}
          <div class="placeholder"><button onclick={() => (creating = true)}>Open a project folder</button></div>
        {/if}
      </div>
      {#if activeConsoleId && (wide || mode === "terminal") && !showProcesses && !creating}
        <div class="keys">
          <!-- pointerdown default would move focus off the keyboard field and close the keyboard. -->
          {#if touch}<button class="kbd" onpointerdown={(e) => e.preventDefault()} onclick={() => terminal?.toggleKeyboard()} title="Keyboard">⌨</button>{/if}
          {#each keys as [label, seq]}
            <button onpointerdown={(e) => e.preventDefault()} onclick={() => terminal?.sendKey(seq)}>{label}</button>
          {/each}
        </div>
      {/if}
    </section>

    {#if showPanel && panel && activeSpace}
      {#if !panelMax}
        <div class="resizer" role="separator" aria-orientation="vertical" aria-label="Resize panel" onpointerdown={startResize}></div>
      {/if}
      <section class="panel" class:max={panelMax} style:width={panelMax ? null : `${panelWidth}px`}>
        <nav class="ptabs">
          {#each views as [v, label]}
            <button class:on={panel === v} onclick={() => { panel = v; localStorage.setItem("hydro.panel", v); }}>{label}</button>
          {/each}
          <span class="grow"></span>
          <button class="ghost" title={panelMax ? "Restore" : "Maximize"} onclick={() => (panelMax = !panelMax)}>{panelMax ? "⤡" : "⤢"}</button>
          <button class="ghost" title="Close panel" onclick={() => openView(panel!)}>×</button>
        </nav>
        <div class="panel-body">
          {#key panel}
            {#await loaders[panel]()}
              <div class="placeholder">Loading…</div>
            {:then view}
              <view.default {token} space={activeSpace} compact={!panelMax && panelWidth < 760} />
            {/await}
          {/key}
        </div>
      </section>
    {/if}
  </div>
{/if}
