<script lang="ts">
  // The phone's "Needs you" card (artboard design/hydro-compact/03 screens 1-2): the agents waiting for you, their
  // question and where they run; a tap on the card or Reply opens that console. The first three, then a link to the
  // rest. Lazy, inside the Machines and Projects screens.
  import type { AgentRef, Machine } from "./machines";
  import { waitingText } from "./agentState";
  import { elapsedShort } from "./sidebar";
  import AgentIcon from "./AgentIcon.svelte";

  let {
    items,
    now,
    onopen,
    onmore,
  }: {
    items: { machine: Machine | null; ref: AgentRef }[];
    now: number;
    onopen: (item: { machine: Machine | null; ref: AgentRef }) => void;
    /** Shows every agent (the Agents tab); without it the card lists them all. */
    onmore?: () => void;
  } = $props();

  let shown = $derived(onmore ? items.slice(0, 3) : items);
</script>

{#each shown as it (it.ref.console.id)}
  {@const a = it.ref.agent}
  {@const ago = a.activity ? elapsedShort(a.activity.since, now) : ""}
  <div class="mini" role="status">
    <AgentIcon kind={a.kind} label={a.label} state="waiting" size={24} />
    <button class="tx" onclick={() => onopen(it)}>
      <b>{waitingText(a)}</b>
      <span>{it.machine ? `${it.machine.name} › ` : ""}{it.ref.space.name} · {it.ref.console.name?.trim() || it.ref.console.title}{ago ? ` · ${ago}` : ""}</span>
    </button>
    <button class="btn filled sm reply" onclick={() => onopen(it)}>Responder</button>
  </div>
{/each}
{#if onmore && items.length > shown.length}
  <button class="more" onclick={onmore}>{items.length - shown.length} más te necesitan · Agentes</button>
{/if}

<style>
  /* Amber tint and edge, the question in --on-waiting-container (10.2:1 on the tint over --surface). */
  .mini { display: flex; align-items: center; gap: 10px; padding: 6px 10px 6px 12px; margin: 8px 12px; border-radius: var(--r-md); background: var(--waiting-tint); border: 1px solid color-mix(in srgb, var(--waiting) 35%, transparent); }
  .tx { flex: 1; min-width: 0; display: flex; flex-direction: column; align-items: stretch; min-height: 44px; justify-content: center; padding: 0; background: transparent; border-radius: 0; text-align: left; }
  .tx:hover, .tx:active { box-shadow: none; }
  .tx b, .tx span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .tx b { font-size: 13px; line-height: 18px; font-weight: 600; color: var(--on-waiting-container); }
  .tx span { font: 11.5px/16px var(--mono); color: var(--on-surface-variant); }
  .reply { height: 40px; padding: 0 16px; background: var(--waiting); color: var(--on-waiting); font-weight: 600; flex: none; }
  .more { display: block; width: calc(100% - 24px); min-height: 40px; margin: -4px 12px 4px; padding: 0 12px; background: transparent; border-radius: var(--r-sm); color: var(--waiting); font-size: 12.5px; text-align: left; }
</style>
