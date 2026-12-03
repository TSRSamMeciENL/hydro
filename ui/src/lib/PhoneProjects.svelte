<script lang="ts">
  // A machine's projects on the phone (artboard design/hydro-compact/03 screen 2): who waits for you, then the projects
  // grouped like the desktop sidebar (Windows as "This computer", then one group per WSL distro), each row with its
  // avatar chip, the lead agent's question or activity (else the branch and consoles) and a state chip, and the
  // "Project" button in the thumb zone. Loaded on demand; its top bar and bottom navigation stay in App.svelte.
  import type { Space } from "./api";
  import type { AgentRef, Machine } from "./machines";
  import { leadAgent } from "./mobile";
  import { agentLook } from "./agentState";
  import { wslDistro } from "./wsl";
  import { groupSpaces, projectAvatar, projectRow } from "./sidebar";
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
  let groups = $derived(groupSpaces(spaces, wslDistro));
  const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;
</script>

<div class="pscroll">
  <NeedsYouCard items={waiting} {now} onopen={(w: { machine: Machine | null; ref: AgentRef }) => onreply(w.ref)} />
  {#each groups as g (g.distro ?? "")}
    <div class="ph label-s">
      {#if g.distro}<span class="wsl">WSL</span>{/if}<span class="gl">{g.label}</span>
      <span class="n" title={plural(g.spaces.length, "proyecto")}>{g.spaces.length}</span>
    </div>
    {#each g.spaces as s (s.id)}
      {@const row = projectRow(s, leadAgent(s), branches[s.id], now)}
      <button class="prow" class:wait={row.tone === "waiting"} onclick={() => onpick(s.id)} title={s.cwd}>
        <span class="av" aria-hidden="true">{projectAvatar(s.name)}</span>
        <span class="tx">
          <b>{s.name}</b>
          <span>{#if row.text}{row.text}{:else}{#if row.branch}<span class="br">{row.branch}</span>{" · "}{/if}{row.consoles}{/if}</span>
        </span>
        {#if row.tone}
          <span class="chip status {row.tone}"><span class="dot {row.tone}"></span>{agentLook(row.tone).label}</span>
        {:else}
          <Icon name="i-chev" size={18} />
        {/if}
      </button>
    {/each}
  {:else}
    <p class="hint">Aún no hay proyectos. Abre una carpeta de proyecto para empezar.</p>
  {/each}
</div>
<button class="fab" onclick={oncreate}><Icon name="i-add" />Proyecto</button>

<style>
  .pscroll { flex: 1; overflow: auto; padding: 0 0 96px; }
  /* Group headings: monospace caps, --outline (5.84:1 on --surface), the count at the right. */
  .ph { display: flex; align-items: center; gap: 6px; height: 32px; margin: 0; padding: 0 16px; font: 600 11px/14px var(--mono); letter-spacing: 0.08em; color: var(--outline); text-transform: uppercase; }
  .ph .gl { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ph .n { font-weight: 500; letter-spacing: 0; }
  .wsl { flex: none; padding: 0 4px; border-radius: var(--r-xs); background: var(--surface-highest); color: var(--on-surface-variant); font: 600 10px/14px var(--font); letter-spacing: 0.04em; }
  .hint { margin: 4px 16px; font-size: 12px; color: var(--on-surface-variant); line-height: 1.4; }
  /* A project row: a full-width 52 px target over a 1 px divider; a waiting one gets the amber tint. */
  .prow { width: 100%; display: flex; align-items: center; gap: 12px; min-height: var(--p-row); padding: 6px 12px 6px 16px; border-radius: 0; border-bottom: 1px solid var(--surface-container); background: transparent; text-align: left; }
  .prow.wait { background: var(--waiting-tint); }
  .av { width: 28px; height: 24px; flex: none; display: grid; place-items: center; border-radius: var(--r-xs); background: var(--surface-highest); color: var(--on-surface-variant); font: 600 11px/1 var(--mono); }
  .tx { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .tx b { font-size: 14px; line-height: 19px; font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .tx > span { font-size: 12px; line-height: 16px; color: var(--outline); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .prow.wait .tx > span { color: var(--on-waiting-container); }
  .br { font: 11.5px var(--mono); }
  .chip { flex: none; }
  .prow > :global(svg:last-child) { width: 16px; height: 16px; color: var(--outline); flex: none; }
  .fab { position: absolute; right: 16px; bottom: 16px; height: 48px; padding: 0 18px 0 14px; border-radius: var(--r-lg); background: var(--primary-container); color: var(--on-primary-container); display: flex; align-items: center; gap: 8px; font-weight: 600; box-shadow: 0 4px 10px rgba(0, 0, 0, 0.35); }
</style>
