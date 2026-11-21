<script lang="ts">
  import { onMount } from "svelte";
  import { api, clearToken, initToken, saveToken, Unauthorized, type Space } from "./lib/api";
  // Review modes load on first use, so opening a console only downloads the terminal.
  const loadFiles = () => import("./lib/Files.svelte");
  const loadChanges = () => import("./lib/Changes.svelte");
  const loadPulls = () => import("./lib/Pulls.svelte");
  const loadProcesses = () => import("./lib/Processes.svelte");
  import Terminal from "./lib/Terminal.svelte";

  let token = $state<string | null>(initToken());
  let tokenInput = $state("");
  let spaces = $state<Space[]>([]);
  let activeSpaceId = $state<string | null>(null);
  let activeConsoleId = $state<string | null>(null);
  let error = $state<string | null>(null);
  let drawerOpen = $state(false);
  let creating = $state(false);
  let newName = $state("");
  let newCwd = $state("");
  let terminal = $state<ReturnType<typeof Terminal> | null>(null);
  let mode = $state<"terminal" | "files" | "changes" | "prs">("terminal");
  let showProcesses = $state(false);

  function openConsole(spaceId: string, consoleId: string) {
    activeSpaceId = spaceId;
    activeConsoleId = consoleId;
    mode = "terminal";
    showProcesses = false;
  }
  const touch = matchMedia("(pointer: coarse)").matches;
  let draft = $state("");
  let withEnter = $state(true);
  let composer: HTMLInputElement | undefined = $state();

  function sendDraft(ev: SubmitEvent) {
    ev.preventDefault();
    const text = draft;
    draft = "";
    if (text) terminal?.sendKey(text);
    // Enter as its own write, so TUIs do not read text and Enter as one pasted chunk.
    if (withEnter || !text) setTimeout(() => terminal?.sendKey("\r"), 40);
    composer?.focus();
  }

  function composerKey(ev: KeyboardEvent) {
    // With nothing typed, Backspace edits the TUI's own line.
    if (ev.key === "Backspace" && draft === "") {
      ev.preventDefault();
      terminal?.sendKey("\x7f");
    }
  }

  let activeSpace = $derived(spaces.find((s) => s.id === activeSpaceId) ?? null);
  const agentsOf = (s: Space) => s.consoles.filter((c) => c.agent);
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
    activeSpaceId = id;
    activeConsoleId = spaces.find((s) => s.id === id)?.consoles.at(-1)?.id ?? null;
    drawerOpen = false;
  }

  async function createSpace(ev: SubmitEvent) {
    ev.preventDefault();
    const space = await call<Space>("POST", "/spaces", { name: newName, cwd: newCwd });
    if (!space) return;
    newName = "";
    newCwd = "";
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
        <button class="ghost" title="New space" onclick={() => (creating = !creating)}>+</button>
      </header>
      {#if creating}
        <form class="new-space" onsubmit={createSpace}>
          <input placeholder="name" bind:value={newName} required />
          <input placeholder="directory, e.g. C:\proyectos git\app" bind:value={newCwd} required />
          <button type="submit">Create space</button>
        </form>
      {/if}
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
      <button class="procs-btn" class:on={showProcesses} onclick={() => { showProcesses = !showProcesses; drawerOpen = false; }}>
        ⚙ Processes
      </button>
    </aside>
    <button class="scrim" aria-label="Close menu" onclick={() => (drawerOpen = false)}></button>

    <section class="main">
      <nav class="tabs">
        <button class="ghost menu" aria-label="Spaces" onclick={() => (drawerOpen = !drawerOpen)}>☰</button>
        {#if activeSpace}
          <div class="modes">
            <button class:on={mode === "terminal"} onclick={() => (mode = "terminal")}>Terminal</button>
            <button class:on={mode === "files"} onclick={() => (mode = "files")}>Files</button>
            <button class:on={mode === "changes"} onclick={() => (mode = "changes")}>Changes</button>
            <button class:on={mode === "prs"} onclick={() => (mode = "prs")}>PRs</button>
          </div>
        {/if}
        {#if activeSpace && mode === "terminal"}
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
        {#if showProcesses}
          {#await loadProcesses() then view}
            <view.default {token} onopen={openConsole} onchange={refresh} />
          {/await}
        {:else if activeSpace && mode !== "terminal"}
          {#await mode === "files" ? loadFiles() : mode === "changes" ? loadChanges() : loadPulls()}
            <div class="placeholder">Loading…</div>
          {:then view}
            <view.default {token} space={activeSpace} />
          {/await}
        {:else if activeConsoleId}
          {#key activeConsoleId}
            <Terminal bind:this={terminal} {token} consoleId={activeConsoleId} />
          {/key}
        {:else if activeSpace}
          <div class="placeholder"><button onclick={newConsole}>Open a console in {activeSpace.name}</button></div>
        {:else}
          <div class="placeholder">Create a space to start.</div>
        {/if}
      </div>
      {#if activeConsoleId && mode === "terminal" && touch && !showProcesses}
        <form class="compose" onsubmit={sendDraft}>
          <input
            bind:this={composer}
            bind:value={draft}
            onkeydown={composerKey}
            placeholder="Type here, then send"
            enterkeyhint="send"
            autocomplete="off"
          />
          <button type="button" class="ghost" class:on={withEnter} title="Press Enter after sending" onclick={() => (withEnter = !withEnter)}>⏎</button>
          <button type="submit">Send</button>
        </form>
      {/if}
      {#if activeConsoleId && mode === "terminal" && !showProcesses}
        <div class="keys">
          {#each keys as [label, seq]}
            <button onclick={() => terminal?.sendKey(seq)}>{label}</button>
          {/each}
        </div>
      {/if}
    </section>
  </div>
{/if}
