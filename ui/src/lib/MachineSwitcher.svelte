<script lang="ts">
  // The desktop's machine menu (hydro-floating S7, artboard 12): this machine and the ones linked with a pairing code,
  // each with its state in words and the agents waiting there, then "Conectar a otro equipo…" and "Vincular un teléfono
  // o PC…". The row's rules live in machines.ts (`switchRows`); Sidebar.svelte loads this chunk on the first click.
  import { machineState } from "./machines";
import { machineDetail, machineIcon, type SwitchRow } from "./devices";
  import Icon from "./Icon.svelte";

  let { rows, onpick, onconnect, onlink, onclose }: {
    rows: SwitchRow[];
    onpick: (id: string) => void;
    onconnect: () => void;
    onlink: () => void;
    onclose: () => void;
  } = $props();

  let box = $state<HTMLDivElement>();

  /** Esc closes it, and so does a click anywhere else. */
  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      onclose();
    }
  }

  function onPointer(e: PointerEvent) {
    if (box && e.target instanceof Node && !box.contains(e.target) && !(e.target instanceof Element && e.target.closest(".host"))) onclose();
  }
</script>

<svelte:window onkeydown={onKey} onpointerdown={onPointer} />

<div class="pop" role="menu" aria-label="Equipos" bind:this={box}>
  <div class="ph">Equipos</div>
  {#each rows as row (row.machine.id)}
    {@const look = machineState(row.state)}
    <button class="mi" class:on={row.active} role="menuitemradio" aria-checked={row.active} onclick={() => onpick(row.machine.id)}>
      <Icon name={machineIcon(row.machine)} size={16} />
      <span class="tx">
        <span class="nm">{row.machine.name}</span>
        <span class="hint">{row.active ? "Este equipo · " : ""}{look.text}{row.state === "online" ? ` · ${machineDetail(row.machine)}` : ""}</span>
      </span>
      {#if row.waiting}<span class="badge w" title="{row.waiting} te necesita">{row.waiting}</span>{/if}
      {#if row.active}<Icon name="i-check" size={16} />{:else}<span class="dot {look.dot}"></span>{/if}
    </button>
  {/each}
  <div class="psep"></div>
  <button class="mi plain" role="menuitem" onclick={onconnect}><Icon name="i-link" size={16} />Conectar a otro equipo…</button>
  <button class="mi plain" role="menuitem" onclick={onlink}><Icon name="i-add" size={16} />Vincular un teléfono o PC…</button>
</div>

<style>
  /* The popover of artboard 12: --surface-container, the dialog radius and shadow, 32 px rows. */
  .pop { position: absolute; left: 8px; top: calc(100% - 4px); z-index: 12; width: calc(100% - 16px); max-width: 320px; padding: 6px; border: 1px solid var(--panel-line); border-radius: var(--r-md); background: var(--surface-container); box-shadow: var(--shadow-dialog); }
  .ph { padding: 8px 10px 4px; font: 600 10.5px/16px var(--font); letter-spacing: 0.06em; text-transform: uppercase; color: var(--outline); }
  .mi { display: flex; align-items: center; gap: 10px; width: 100%; min-height: 44px; padding: 4px 10px; border-radius: var(--r-sm); text-align: left; background: transparent; }
  .mi:hover, .mi.on { background: var(--hover); }
  .mi.plain { min-height: 32px; font-size: 13px; }
  .mi > :global(svg) { flex: none; color: var(--on-surface-variant); }
  .mi .tx { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .mi .nm { font-size: 13px; line-height: 18px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .mi .hint { font: 11.5px/16px var(--mono); color: var(--outline); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .mi .badge.w { flex: none; min-width: 16px; height: 16px; padding: 0 5px; border-radius: var(--r-full); background: var(--waiting); color: var(--on-waiting); font: 600 10.5px/16px var(--mono); text-align: center; }
  .psep { height: 1px; margin: 6px 4px; background: var(--panel-line); }
</style>
