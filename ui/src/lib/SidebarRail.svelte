<script lang="ts">
  // The left panel folded to its 52 px rail (odd/tasks/sidebar-redesign.md S2, artboard design/hydro-sidebar/01 case 3):
  // the project avatars on top with their waiting count, the agents with their state ring at the bottom, every button
  // labelled for a screen reader and with the same words in its tooltip. Sidebar.svelte draws the expand button.
  import type { Space } from "./api";
  import type { AgentRef } from "./machines";
  import { machineStatus } from "./machines";
  import { agentLook } from "./agentState";
  import { branchLabel, projectAvatar, spaceBadge } from "./sidebar";
  import { consoleLabel } from "./consoleTabs";
  import Icon from "./Icon.svelte";
  import AgentIcon from "./AgentIcon.svelte";

  let {
    spaces,
    branches,
    changed,
    agents,
    activeSpaceId,
    activeConsoleId,
    page,
    settingsOpen,
    onselect,
    onopen,
    onprocesses,
    onsettings,
  }: {
    spaces: Space[];
    branches: Record<string, string | null>;
    changed: Record<string, number>;
    agents: AgentRef[];
    activeSpaceId: string | null;
    activeConsoleId: string | null;
    page: "console" | "processes";
    settingsOpen: boolean;
    onselect: (id: string) => void;
    onopen: (spaceId: string, consoleId: string) => void;
    onprocesses: () => void;
    onsettings: () => void;
  } = $props();

  /** A project's tooltip: its name, its branch and how many files it changed, as the artboard's rail does. */
  function projectTitle(space: Space): string {
    const br = branchLabel(branches[space.id]);
    const n = changed[space.id];
    return [space.name, br.text, n ? `±${n}` : ""].filter(Boolean).join(" · ");
  }
</script>

<div class="railsec" aria-label="Projects">
  {#each spaces as space (space.id)}
    {@const on = space.id === activeSpaceId && page === "console"}
    {@const badge = spaceBadge(space, machineStatus)}
    <button class="railbtn" class:on aria-label={space.name} title={projectTitle(space)} onclick={() => onselect(space.id)}>
      <span class="av" aria-hidden="true">{projectAvatar(space.name)}</span>
      {#if badge?.tone === "waiting"}<span class="nb" aria-hidden="true">{badge.count}</span>{/if}
    </button>
  {/each}
</div>

<div class="railsec foot" aria-label="Agents">
  {#each agents as a (a.console.id)}
    {@const on = a.console.id === activeConsoleId && page === "console"}
    {@const look = agentLook(a.agent.state).label}
    <button
      class="railbtn"
      class:on
      aria-label="{a.agent.label} · {a.space.name} — {look}"
      title="{a.space.name} › {consoleLabel(a.console)} — {look}"
      onclick={() => onopen(a.space.id, a.console.id)}
    >
      <AgentIcon kind={a.agent.kind} label={a.agent.label} state={a.agent.state} size={24} />
    </button>
  {/each}
  <button class="railbtn tiny" class:on={page === "processes"} aria-label="Processes" title="Processes" onclick={onprocesses}>
    <Icon name="i-cpu" size={18} />
  </button>
  <button class="railbtn tiny" class:on={settingsOpen} aria-label="Settings" title="Settings" onclick={onsettings}>
    <Icon name="i-tune" size={18} />
  </button>
</div>

<style>
  /* A rail section scrolls on its own and never passes half the panel's height (S1); the agents' one is anchored. */
  .railsec { display: flex; flex-direction: column; align-items: center; gap: 2px; width: 100%; padding: 6px 0; min-height: 0; overflow: auto; max-height: 50%; flex: 0 1 auto; }
  .railsec.foot { margin-top: auto; border-top: var(--hair); flex: 0 0 auto; }
  /* 40×36 buttons, 24×22 avatars: a mouse-sized target in a 52 px rail. The selected one keeps the accent bar. */
  .railbtn { position: relative; width: 40px; height: 36px; padding: 0; display: grid; place-items: center; flex: none; background: transparent; color: var(--on-surface-variant); border-radius: var(--r-xs); }
  .railbtn:hover { color: var(--on-surface); }
  .railbtn.tiny { height: 32px; }
  .railbtn.on::before { content: ""; position: absolute; left: -6px; top: 8px; bottom: 8px; width: 3px; border-radius: 2px; background: var(--primary); }
  .railbtn.on .av { background: var(--primary-container); color: var(--on-primary-container); }
  .av { width: 24px; height: 22px; display: grid; place-items: center; border-radius: var(--r-xs); background: var(--surface-highest); color: var(--on-surface-variant); font: 600 11px/1 var(--mono); text-transform: lowercase; }
  /* "2 need you" over the avatar: colour, number and shape, with the count in the button's own label. */
  .nb { position: absolute; top: 2px; right: 0; min-width: 16px; height: 16px; padding: 0 3px; border-radius: var(--r-full); background: var(--waiting); color: var(--on-waiting); font: 700 10.5px/16px var(--mono); text-align: center; }
</style>
