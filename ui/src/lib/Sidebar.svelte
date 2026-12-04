<script lang="ts">
  // The desktop left panel's shell (odd/tasks/sidebar-redesign.md S1-S2, artboard design/hydro-sidebar/01): the brand row
  // with the collapse button, then either the open panel (Drawer.svelte: projects and agents) or the 52 px rail
  // (SidebarRail.svelte). App.svelte loads this file as a lazy chunk and keeps the frame, its width and its background,
  // so nothing jumps while it arrives.
  import type { AgentInfo, Space } from "./api";
  import { switchRows } from "./devices";
  import type { AgentRef, Machine, MachineState, PairedEntry } from "./machines";
  import Drawer from "./Drawer.svelte";
  import SidebarRail from "./SidebarRail.svelte";
  import Icon from "./Icon.svelte";

  let {
    rail,
    ontoggle,
    spaces,
    branches,
    repos = {},
    changed,
    agents,
    activeSpaceId,
    activeConsoleId,
    page,
    settingsOpen,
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
    machines,
    probes,
    activeId,
    reachable,
    homeSpaces,
    onpick,
    onlinked,
    onlink,
  }: {
    /** Folded to the 52 px rail. */
    rail: boolean;
    /** The collapse (open) or expand (rail) button; the shortcut calls the same thing. */
    ontoggle: () => void;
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
    /** This machine and the linked ones, for the brand row's menu (hydro-floating S7). */
    machines: Machine[];
    /** What each linked machine answered last. */
    probes: Record<string, { state: MachineState; spaces: Space[] | null }>;
    /** The machine the page works in. */
    activeId: string;
    reachable: boolean;
    /** This PC's own spaces: the machine on screen may be another one, whose waiters are not this row's. */
    homeSpaces: Space[];
    onpick: (id: string) => void;
    /** A machine was linked: App keeps it and probes it. */
    onlinked: (entry: PairedEntry) => void;
    /** Ajustes › Equipos y dispositivos, to show this PC's pairing code. */
    onlink: () => void;
  } = $props();

  // The machine menu and the connect dialog are their own chunks: the brand row holds only the button.
  const loadSwitch = () => import("./MachineSwitcher.svelte");
  const loadConnect = () => import("./ConnectMachine.svelte");
  let menu = $state(false);
  let connecting = $state(false);
  let rows = $derived(switchRows(machines, probes, activeId, reachable, homeSpaces));
  let here = $derived(rows.find((r) => r.active) ?? rows[0]);

  function pick(id: string) {
    menu = false;
    if (id !== activeId) onpick(id);
  }
</script>

<!-- One icon each for folding and unfolding the panel; drawn here rather than in a sprite, so a lazy chunk never waits
     for the symbols. -->
{#snippet chev()}
  <svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="m6 9 6 6 6-6" /></svg>
{/snippet}

{#snippet fold(open: boolean)}
  <svg class="i" viewBox="0 0 16 16" aria-hidden="true">
    <rect x="1.5" y="2.5" width="13" height="11" rx="2" />
    <path d="M6 2.5v11" />
    <path d={open ? "M11 6.5 9.5 8l1.5 1.5" : "M9 6.5 10.5 8 9 9.5"} />
  </svg>
{/snippet}

{#if rail}
  <div class="brand rail" data-tauri-drag-region>
    <button class="logo rail-toggle" aria-label="Expandir el panel lateral (Ctrl+Shift+B)" title="Expandir el panel lateral · Ctrl+Shift+B" onclick={ontoggle}>
      <Icon name="i-hydro" size={18} />
    </button>
  </div>
  <SidebarRail {spaces} {branches} {agents} {activeSpaceId} {activeConsoleId} {page} {settingsOpen} {onselect} {onopen} {onprocesses} {onsettings} {oncreate} />
{:else}
  <!-- The desktop app's title bar starts at this row's right edge, so its empty parts drag the window like the bar's
       (sidebar-redesign S10); the collapse button keeps its own hit area outside the drag regions. -->
  <div class="brand" data-tauri-drag-region>
    <span class="logo" data-tauri-drag-region><Icon name="i-hydro" size={18} /></span>
    <span class="name" data-tauri-drag-region>Hydro</span>
    <!-- The machine the page works in is a menu (S7): it lists this machine and the linked ones. -->
    <button class="host" class:on={menu} aria-haspopup="menu" aria-expanded={menu} title={error ? `Error: ${error}` : "Cambiar de equipo"} onclick={() => (menu = !menu)}>
      <span class="dot {error ? 'error' : 'done'}"></span>{here?.machine.name ?? location.hostname}{@render chev()}
    </button>
    <button class="icon-btn rail-toggle" aria-label="Contraer el panel lateral (Ctrl+Shift+B)" title="Contraer el panel lateral · Ctrl+Shift+B" onclick={ontoggle}>
      {@render fold(true)}
    </button>
    {#if menu}
      {#await loadSwitch() then view}
        <view.default {rows} onpick={pick} onconnect={() => { menu = false; connecting = true; }} onlink={() => { menu = false; onlink(); }} onclose={() => (menu = false)} />
      {:catch}
        <div class="chunk" role="alert">No se pudo abrir la lista de equipos. <button class="btn tonal sm" onclick={() => location.reload()}>Recargar</button></div>
      {/await}
    {/if}
  </div>
  <Drawer {spaces} {branches} {repos} {changed} {agents} {activeSpaceId} {activeConsoleId} {page} {settingsOpen} {now} {hooks} {tip} {oncreate} {onselect} {ondelete} {onopen} {onprocesses} {onsettings} />
{/if}

{#if connecting}
  {#await loadConnect() then view}
    <view.default onlinked={(entry: PairedEntry) => { connecting = false; onlinked(entry); }} oncancel={() => (connecting = false)} />
  {:catch}
    <div class="chunk" role="alert">No se pudo abrir el diálogo. <button class="btn tonal sm" onclick={() => location.reload()}>Recargar</button></div>
  {/await}
{/if}

<style>
  /* The brand row is the left panel's header: 44 px like the right panel's heads (hydro-floating S8), while the Tauri
     title bar keeps its 40 px (S14) — the panel climbs over the bar's row and its head is the taller of the two. The
     18 px mark, the name, the machine menu and the collapse button share the mockup's 9 px gaps and 14 px inset. */
  .brand { display: flex; align-items: center; gap: 9px; height: var(--brand-h); padding: 0 8px 0 14px; border-bottom: var(--hair); flex: none; min-width: 0; position: relative; }
  .brand.rail { padding: 0; justify-content: center; }
  .logo { width: 18px; height: 18px; border-radius: 5px; background: linear-gradient(135deg, var(--primary-container), var(--on-primary)); color: var(--on-primary-container); display: grid; place-items: center; flex: none; }
  .logo :global(svg) { width: 12px; height: 12px; }
  .brand.rail .logo { border: 0; padding: 0; }
  .name { font: 600 14px/20px var(--font); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; flex: none; }
  /* The machine as a plain button (item 3): the state dot and an 11.5 px mono name, no pill; its chevron waits for a
     hover or a keyboard focus. */
  .host { display: inline-flex; align-items: center; gap: 6px; height: 22px; min-width: 0; padding: 0; border: 0; background: transparent; color: var(--on-surface-variant); font: 11.5px/16px var(--mono); }
  .host:hover, .host.on { color: var(--on-surface); }
  .host > .dot { flex: none; }
  .host .i { width: 13px; height: 13px; flex: none; opacity: 0; }
  .host:hover .i, .host:focus-visible .i, .host.on .i { opacity: 1; }
  /* A lazy chunk that cannot load says so instead of leaving an empty corner. */
  .chunk { position: absolute; left: 8px; top: calc(100% - 4px); z-index: 13; width: calc(100% - 16px); padding: 8px 10px; border: 1px solid var(--panel-line); border-radius: var(--r-sm); background: var(--surface-container); box-shadow: var(--shadow-dialog); font: var(--t-meta); color: var(--on-surface-variant); }
  .rail-toggle { margin-left: auto; color: var(--on-surface-variant); }
  .brand.rail .rail-toggle { margin: 0; }
  .rail-toggle:hover { color: var(--on-surface); }
  .i { width: 16px; height: 16px; flex: none; fill: none; stroke: currentColor; stroke-width: 1.6; stroke-linecap: round; stroke-linejoin: round; }
</style>
