<script lang="ts">
  // A machine's projects on the phone (hydro-floating S1, artboard design/hydro-floating/08 screen 2): the violet
  // "Needs you" card, a filter field, then the projects grouped like the desktop sidebar (Windows first, then one group
  // per WSL distro) as floating cards — a tone tile, the name, a mono branch/consoles line and a state dot — and the
  // "Proyecto" button in the thumb zone. Its top bar and bottom navigation stay in App.svelte.
  import type { Space } from "./api";
  import type { AgentRef, Machine } from "./machines";
  import { leadAgent, projectDetail } from "./mobile";
  import { branchLabel, groupSpaces, matchesProject, projectAvatar } from "./sidebar";
  import { wslDistro } from "./wsl";
  import Icon from "./Icon.svelte";
  import NeedsYouCard from "./NeedsYouCard.svelte";

  let {
    spaces,
    branches,
    agents,
    now,
    onpick,
    onreply,
    oncreate,
  }: {
    spaces: Space[];
    branches: Record<string, string | null>;
    agents: AgentRef[];
    now: number;
    onpick: (spaceId: string) => void;
    onreply: (a: AgentRef) => void;
    oncreate: () => void;
  } = $props();

  let waiting = $derived(agents.filter((a) => a.agent.state === "waiting").map((ref) => ({ machine: null, ref })));
  let query = $state("");
  /** The five tile tones of artboard 08, cycled by position; a colour only ever stands beside the project's name. */
  const TONES = ["t-a", "t-b", "t-c", "t-d", "t-e"];
  let groups = $derived(
    groupSpaces(spaces, wslDistro)
      .map((g) => ({ ...g, spaces: g.spaces.filter((s) => matchesProject(s, query)) }))
      .filter((g) => g.spaces.length),
  );
</script>

<div class="pscroll">
  <NeedsYouCard items={waiting} {now} onopen={(w: { machine: Machine | null; ref: AgentRef }) => onreply(w.ref)} />
  <label class="search">
    <Icon name="i-search" size={16} />
    <input type="search" placeholder="Filtrar proyectos" bind:value={query} aria-label="Filtrar proyectos" />
  </label>
  {#each groups as g, gi (g.distro ?? "")}
    <div class="sec">
      {#if g.distro}<span class="wsl">WSL</span>{/if}<span class="gl">{g.label}</span>
      <span class="n">{g.spaces.length}</span>
    </div>
    {#each g.spaces as s, i (s.id)}
      {@const lead = leadAgent(s)}
      {@const br = branchLabel(branches[s.id])}
      <button class="card proj" class:wait={lead?.state === "waiting"} onclick={() => onpick(s.id)} title={s.cwd}>
        <span class="ptile {TONES[(gi + i) % TONES.length]}" aria-hidden="true">{projectAvatar(s.name).slice(0, 1).toUpperCase()}</span>
        <span class="tx">
          <b>{s.name}</b>
          <span class="meta">{projectDetail(br.text || null, s.consoles.length)}</span>
        </span>
        {#if lead}<span class="dot {lead.state}"></span>{/if}
        <Icon name="i-chev" size={16} />
      </button>
    {/each}
  {:else}
    <p class="hint">Aún no hay proyectos. Abre una carpeta de proyecto para empezar.</p>
  {/each}
</div>
<button class="fab" onclick={oncreate}><Icon name="i-add" size={18} />Proyecto</button>

<style>
  .pscroll { flex: 1; overflow: auto; padding: 4px 12px 96px; display: flex; flex-direction: column; gap: 8px; }
  /* The filter field (artboard 08 screen 2): a hairline well, 38 px, the search glyph at its left. */
  .search { display: flex; align-items: center; gap: 8px; height: 38px; margin-top: 8px; padding: 0 10px; border-radius: var(--r-sm); border: 1px solid var(--panel-line); background: color-mix(in srgb, var(--surface-lowest) 35%, transparent); color: var(--outline); flex: none; }
  .search input { flex: 1; min-width: 0; height: 100%; padding: 0; border: 0; border-radius: 0; background: transparent; color: var(--on-surface); font-size: 13px; }
  .search input:focus { outline: none; }
  /* Section label (artboard 08 `.sec`): uppercase, dim, the group's count in the mono stack. */
  .sec { display: flex; align-items: center; gap: 6px; height: 28px; padding: 0 4px; font-size: 10.5px; font-weight: 600; letter-spacing: 0.06em; text-transform: uppercase; color: var(--outline); }
  .sec .gl { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sec .n { font-family: var(--mono); letter-spacing: 0; }
  .wsl { flex: none; padding: 0 4px; border-radius: var(--r-xs); background: var(--secondary-container); color: var(--on-secondary-container); font: 600 10px/14px var(--mono); letter-spacing: 0.04em; }
  .hint { margin: 4px; font-size: 12.5px; color: var(--on-surface-variant); line-height: 1.4; }
  /* A project card (artboard 08 `.pcard`): the tile, the name, the mono line, the state dot and the chevron. */
  .card { display: flex; align-items: center; gap: 12px; padding: 12px; border-radius: var(--r-md); border: 1px solid var(--panel-line); background: var(--panel-bg); text-align: left; }
  .proj { width: 100%; }
  .proj.wait { background: var(--waiting-tint); border-color: var(--waiting-line); }
  /* The tone tile: the project's initials on one of the five tonal pairs. */
  .ptile { width: 30px; height: 30px; flex: none; display: inline-grid; place-items: center; border-radius: var(--r-xs); font: 700 11px/1 var(--font); }
  .t-a { background: var(--primary-container); color: var(--on-primary-container); }
  .t-b { background: var(--secondary-container); color: var(--on-secondary-container); }
  .t-c { background: var(--done-container); color: var(--done); }
  .t-d { background: var(--waiting-container); color: var(--on-waiting-container); }
  .t-e { background: var(--closed-bg); color: var(--error); }
  .proj .tx { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .proj .tx b { font-size: 14.5px; line-height: 19px; font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .meta { font-size: 11.5px; line-height: 16px; color: var(--outline); font-family: var(--mono); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .proj > :global(svg:last-child) { width: 16px; height: 16px; color: var(--outline); flex: none; }
  .fab { position: absolute; right: 16px; bottom: 16px; height: 48px; padding: 0 18px 0 14px; border-radius: var(--r-lg); background: var(--primary); color: var(--on-primary); display: flex; align-items: center; gap: 8px; font-size: 13px; font-weight: 600; box-shadow: var(--pop-shadow); }
</style>
