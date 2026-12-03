<script lang="ts">
  // The desktop left panel's shell (odd/tasks/sidebar-redesign.md S1-S2, artboard design/hydro-sidebar/01): the brand row
  // with the collapse button, then either the open panel (Drawer.svelte: projects and agents) or the 52 px rail
  // (SidebarRail.svelte). App.svelte loads this file as a lazy chunk and keeps the frame, its width and its background,
  // so nothing jumps while it arrives.
  import type { AgentInfo, Space } from "./api";
  import type { AgentRef } from "./machines";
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
  }: {
    /** Folded to the 52 px rail. */
    rail: boolean;
    /** The collapse (open) or expand (rail) button; the shortcut calls the same thing. */
    ontoggle: () => void;
    spaces: Space[];
    /** Each space's branch from `git/status` (null: none), absent until fetched. */
    branches: Record<string, string | null>;
    /** How many files each space has changed, absent until fetched. */
    changed: Record<string, number>;
    /** Each space's repository (`GitStatus.repo`; null or absent: unknown): worktrees of one repo list together. */
    repos?: Record<string, string | null>;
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
  } = $props();
</script>

<!-- One icon each for folding and unfolding the panel; drawn here rather than in a sprite, so a lazy chunk never waits
     for the symbols. -->
{#snippet fold(open: boolean)}
  <svg class="i" viewBox="0 0 16 16" aria-hidden="true">
    <rect x="1.5" y="2.5" width="13" height="11" rx="2" />
    <path d="M6 2.5v11" />
    <path d={open ? "M11 6.5 9.5 8l1.5 1.5" : "M9 6.5 10.5 8 9 9.5"} />
  </svg>
{/snippet}

{#if rail}
  <div class="brand rail" data-tauri-drag-region>
    <button class="icon-btn rail-toggle" aria-label="Expandir el panel lateral (Ctrl+Shift+B)" title="Expandir el panel lateral · Ctrl+Shift+B" onclick={ontoggle}>
      {@render fold(false)}
    </button>
  </div>
  <SidebarRail {spaces} {branches} {changed} {agents} {activeSpaceId} {activeConsoleId} {page} {settingsOpen} {onselect} {onopen} {onprocesses} {onsettings} />
{:else}
  <!-- The desktop app's title bar starts at this row's right edge, so its empty parts drag the window like the bar's
       (sidebar-redesign S10); the collapse button keeps its own hit area outside the drag regions. -->
  <div class="brand" data-tauri-drag-region>
    <span class="logo" data-tauri-drag-region><Icon name="i-hydro" size={18} /></span>
    <span class="name" data-tauri-drag-region>Hydro</span>
    <span class="conn" data-tauri-drag-region title={error ? `Error: ${error}` : "Conectado"}><span class="dot {error ? 'error' : 'done'}"></span>{location.hostname}</span>
    <button class="icon-btn rail-toggle" aria-label="Contraer el panel lateral (Ctrl+Shift+B)" title="Contraer el panel lateral · Ctrl+Shift+B" onclick={ontoggle}>
      {@render fold(true)}
    </button>
  </div>
  <Drawer {spaces} {branches} {repos} {changed} {agents} {activeSpaceId} {activeConsoleId} {page} {settingsOpen} {now} {hooks} {tip} {oncreate} {onselect} {ondelete} {onopen} {onprocesses} {onsettings} />
{/if}

<style>
  /* The brand row is --strip tall: the mark, the name and the machine, then the collapse button at the far right. */
  .brand { display: flex; align-items: center; gap: 10px; height: var(--strip); padding: 0 6px 0 12px; border-bottom: var(--hair); flex: none; min-width: 0; }
  .brand.rail { padding: 0; justify-content: center; }
  .logo { width: 22px; height: 22px; border-radius: 6px; background: linear-gradient(135deg, var(--primary-container), var(--on-primary)); color: var(--on-primary-container); display: grid; place-items: center; flex: none; }
  .logo :global(svg) { width: 14px; height: 14px; }
  .name { font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; flex: none; }
  .conn { display: inline-flex; align-items: center; gap: 6px; font: var(--t-meta); color: var(--outline); min-width: 0; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .rail-toggle { margin-left: auto; color: var(--on-surface-variant); }
  .brand.rail .rail-toggle { margin: 0; }
  .rail-toggle:hover { color: var(--on-surface); }
  .i { width: 16px; height: 16px; flex: none; fill: none; stroke: currentColor; stroke-width: 1.6; stroke-linecap: round; stroke-linejoin: round; }
</style>
