<script lang="ts">
  // The left panel folded to its 52 px rail (odd/tasks/sidebar-redesign.md S2, artboard design/hydro-sidebar/01 case 3):
  // the project avatars on top with their waiting count, the agents with their state ring at the bottom, every button
  // labelled for a screen reader and with the same words in its tooltip. Sidebar.svelte draws the expand button.
  import type { Space } from "./api";
  import type { AgentRef } from "./machines";
  import { machineStatus } from "./machines";
  import { agentLook } from "./agentState";
  import { branchLabel, spaceBadge } from "./sidebar";
  import { consoleLabel } from "./consoleTabs";
  import Icon from "./Icon.svelte";
  import AgentIcon from "./AgentIcon.svelte";

  let {
    spaces,
    branches,
    agents,
    activeSpaceId,
    activeConsoleId,
    page,
    settingsOpen,
    onselect,
    onopen,
    onprocesses,
    onsettings,
    oncreate,
  }: {
    spaces: Space[];
    branches: Record<string, string | null>;
    agents: AgentRef[];
    activeSpaceId: string | null;
    activeConsoleId: string | null;
    page: "console" | "processes";
    settingsOpen: boolean;
    onselect: (id: string) => void;
    onopen: (spaceId: string, consoleId: string) => void;
    onprocesses: () => void;
    onsettings: () => void;
    oncreate: () => void;
  } = $props();

  /** The drawer's tone for a project tile, one of the mockup's five (artboard 01 `.t-a`…`.t-e`). */
  function tone(name: string): string {
    let h = 0;
    for (const ch of name.toLowerCase()) h = (h * 31 + (ch.codePointAt(0) ?? 0)) % 5;
    return `t-${"abcde"[h]}`;
  }

  /** A project's tooltip: its name and its branch (S2: no change counts). */
  function projectTitle(space: Space): string {
    return [space.name, branchLabel(branches[space.id]).text].filter(Boolean).join(" · ");
  }
</script>

<div class="railsec" aria-label="Proyectos">
  {#each spaces as space (space.id)}
    {@const on = space.id === activeSpaceId && page === "console"}
    {@const badge = spaceBadge(space, machineStatus)}
    <button class="railbtn" class:on aria-label={space.name} title={projectTitle(space)} onclick={() => onselect(space.id)}>
      <span class="av {tone(space.name)}" aria-hidden="true">{space.name.slice(0, 1).toUpperCase()}</span>
      {#if badge?.tone === "waiting"}<span class="nb" aria-hidden="true">{badge.count}</span>{/if}
    </button>
  {/each}
  <button class="railbtn tiny" title="Abrir proyecto" aria-label="Abrir proyecto" onclick={oncreate}><Icon name="i-plus" size={16} /></button>
</div>

<div class="railsec foot" aria-label="Agentes">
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
  <button class="railbtn tiny" class:on={page === "processes"} aria-label="Procesos" title="Procesos" onclick={onprocesses}>
    <Icon name="i-cpu" size={18} />
  </button>
  <button class="railbtn tiny" class:on={settingsOpen} aria-label="Ajustes" title="Ajustes" onclick={onsettings}>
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
  /* A project tile is one coloured capital letter, the drawer's five tones (artboard 05). */
  .av { width: 22px; height: 22px; display: grid; place-items: center; border-radius: var(--r-xs); font: 700 11px/1 var(--font); }
  .av.t-a { background: var(--primary-container); color: var(--on-primary-container); }
  .av.t-b { background: var(--secondary-container); color: var(--on-secondary-container); }
  .av.t-c { background: var(--done-container); color: var(--done); }
  .av.t-d { background: var(--surface-highest); color: var(--git-mod); }
  .av.t-e { background: var(--closed-bg); color: var(--error); }
  /* "2 need you" over the avatar: colour, number and shape, with the count in the button's own label. */
  .nb { position: absolute; top: 2px; right: 0; min-width: 16px; height: 16px; padding: 0 3px; border-radius: var(--r-full); background: var(--waiting); color: var(--on-waiting); font: 700 10.5px/16px var(--mono); text-align: center; }
</style>
