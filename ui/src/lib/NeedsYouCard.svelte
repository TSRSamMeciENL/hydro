<script lang="ts">
  // The phone's "Needs you" card (hydro-floating S5, artboard design/hydro-floating/08 screen 1): one violet tonal card
  // per agent waiting for you — a 3 px accent bar, the decision headline, where it runs, the question in its own box and
  // "Ver consola" beside the pill "Responder"; both open that console. The first three, then a link to the rest. Lazy,
  // inside the Machines and Projects screens.
  import type { AgentRef, Machine } from "./machines";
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
  <article class="mini" role="status">
    <div class="hd">
      <AgentIcon kind={a.kind} label={a.label} state="waiting" size={24} />
      <div class="who">
        <b>{a.label} necesita una decisión</b>
        <span>{it.machine ? `${it.machine.name} › ` : ""}{it.ref.space.name} · {it.ref.console.name?.trim() || it.ref.console.title}{ago ? ` · ${ago}` : ""}</span>
      </div>
      <span class="chip status waiting"><span class="dot waiting"></span>Te necesita</span>
    </div>
    {#if a.activity?.text}<p class="q">{a.activity.text}</p>{/if}
    <div class="acts">
      <button class="see" onclick={() => onopen(it)}>Ver consola</button>
      <button class="reply" onclick={() => onopen(it)}>Responder</button>
    </div>
  </article>
{/each}
{#if onmore && items.length > shown.length}
  <button class="more" onclick={onmore}>{items.length - shown.length} más te necesitan · Agentes</button>
{/if}

<style>
  /* Artboard 08 `.needs`: a tinted violet gradient, a hairline violet edge, the accent bar and the question's box. */
  .mini { position: relative; overflow: hidden; display: flex; flex-direction: column; gap: 10px; margin: 8px 0 0; padding: 14px 14px 12px 16px; border-radius: var(--r-lg); border: 1px solid var(--waiting-line); background: linear-gradient(160deg, color-mix(in srgb, var(--waiting) 13%, transparent), color-mix(in srgb, var(--waiting) 4%, transparent) 60%); }
  .mini::before { content: ""; position: absolute; left: 0; top: 14px; bottom: 14px; width: 3px; border-radius: 0 3px 3px 0; background: var(--waiting); }
  .hd { display: flex; align-items: flex-start; gap: 10px; }
  .who { flex: 1; min-width: 0; display: flex; flex-direction: column; margin-left: 2px; }
  .hd .chip { flex: none; }
  .who b { font-size: 14px; line-height: 19px; font-weight: 600; color: var(--on-waiting-container); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .who span { font-size: 12.5px; line-height: 17px; color: var(--outline); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .q { margin: 0; padding: 10px 12px; border-radius: var(--r-sm); background: color-mix(in srgb, var(--surface-lowest) 55%, transparent); color: var(--on-waiting-container); font-size: 14px; line-height: 20px; overflow-wrap: anywhere; }
  .acts { display: flex; justify-content: flex-end; gap: 8px; }
  .acts button { height: 36px; padding: 0 14px; border-radius: var(--r-sm); background: transparent; color: var(--on-waiting-container); font-size: 13px; font-weight: 600; }
  .acts button.reply { padding: 0 18px; border-radius: var(--r-full); background: var(--waiting-container); box-shadow: inset 0 0 0 1px var(--waiting-line); }
  .more { display: block; width: 100%; min-height: 40px; margin-top: 4px; padding: 0 4px; border-radius: var(--r-sm); background: transparent; color: var(--waiting); font-size: 12.5px; font-weight: 500; text-align: left; }
</style>
