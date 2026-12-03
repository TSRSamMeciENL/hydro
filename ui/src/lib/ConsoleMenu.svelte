<script lang="ts">
  // The new-console menu (right click, Shift+F10 or the menu key on the strip's "+"): the console kinds this machine
  // can start, with this device's default checked. Mounted once by consoleKind.ts, in the dialog's lazy chunk.
  import Icon from "./Icon.svelte";
  import { isTopLayer } from "./Sheet.svelte";
  import type { Shell } from "./api";
  import type { Picked } from "./consoleMenu";

  let shown = $state<{ items: Shell[]; chosen: string | null; x: number; y: number; resolve: (p: Picked) => void } | null>(null);
  let box = $state<HTMLDivElement>();
  let before: HTMLElement | null = null;

  /** Shows the kinds near `anchor`; Escape, the scrim or a second question answer null. */
  export function open(items: Shell[], chosen: string | null, anchor: HTMLElement): Promise<Picked> {
    shown?.resolve(null);
    if (!shown) before = document.activeElement as HTMLElement | null;
    const at = anchor.getBoundingClientRect();
    return new Promise((resolve) => {
      shown = {
        items,
        chosen,
        x: Math.max(4, Math.min(at.left, innerWidth - 268)),
        y: Math.max(4, Math.min(at.bottom + 4, innerHeight - 240)),
        resolve,
      };
      queueMicrotask(() => box?.focus({ preventScroll: true }));
    });
  }

  /** A kind: it opens, and with `setDefault` it also becomes this device's default for this machine. */
  function pick(shell: Shell, setDefault: boolean) {
    const s = shown;
    if (!s) return;
    shown = null;
    before?.focus?.({ preventScroll: true });
    s.resolve({ shell, setDefault });
  }

  function close() {
    shown?.resolve(null);
    shown = null;
    before?.focus?.({ preventScroll: true });
  }

  // Capture runs before the console's own key handlers; only the top layer answers Escape.
  function onKey(e: KeyboardEvent) {
    if (!shown || e.key !== "Escape" || !isTopLayer(box)) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    close();
  }

  /** Down and Up walk the kinds, like any menu. */
  function arrows(e: KeyboardEvent) {
    if (!shown || (e.key !== "ArrowDown" && e.key !== "ArrowUp")) return;
    const kinds = [...(box?.querySelectorAll<HTMLElement>(".pick") ?? [])];
    if (!kinds.length) return;
    e.preventDefault();
    const at = kinds.indexOf(document.activeElement as HTMLElement);
    const next = e.key === "ArrowDown" ? (at + 1) % kinds.length : at <= 0 ? kinds.length - 1 : at - 1;
    kinds[next].focus();
  }
</script>

<svelte:window onkeydowncapture={onKey} />
{#if shown}
  <button class="scrim" aria-label="Cerrar el menú" onclick={close}></button>
  <div class="menu" role="menu" aria-label="Nueva consola" tabindex="-1" data-layer bind:this={box} onkeydown={arrows} style:left="{shown.x}px" style:top="{shown.y}px">
    <p class="head" aria-hidden="true">Nueva consola</p>
    {#each shown.items as item (item.id)}
      <div class="row">
        <button class="pick" role="menuitem" tabindex="-1" onclick={() => pick(item, false)}>
          <Icon name="i-terminal" size={16} />
          <span class="t">{item.label}</span>
          {#if item.id === shown.chosen}<span class="default">predeterminada</span>{/if}
        </button>
        <button
          class="mark"
          class:on={item.id === shown.chosen}
          tabindex="-1"
          title={item.id === shown.chosen ? `${item.label} es la predeterminada de este dispositivo` : `Usar ${item.label} como predeterminada de este dispositivo`}
          aria-label={item.id === shown.chosen ? `${item.label} es la predeterminada de este dispositivo` : `Usar ${item.label} como predeterminada`}
          aria-pressed={item.id === shown.chosen}
          onclick={() => pick(item, true)}
        >
          <Icon name="i-check" size={16} />
        </button>
      </div>
    {/each}
    <p class="hint">Haz clic para abrir · la marca fija la predeterminada de este dispositivo</p>
  </div>
{/if}

<style>
  .scrim { position: fixed; inset: 0; z-index: 44; padding: 0; border-radius: 0; background: transparent; }
  .scrim:hover, .scrim:active { box-shadow: none; }
  /* The menu recipe (design/hydro-sidebar 03): --surface-high, --r-sm, --shadow-pop, 32 px items, hints at the right. */
  .menu { position: fixed; z-index: 45; width: 280px; padding: 4px; background: var(--surface-high); border: var(--hair); border-radius: var(--r-sm); box-shadow: var(--shadow-pop); outline: none; }
  .head { margin: 2px 8px 4px; font: var(--t-label); letter-spacing: 0.08em; color: var(--outline); text-transform: uppercase; }
  .row { display: flex; align-items: center; gap: 2px; }
  .pick { display: flex; align-items: center; gap: 10px; flex: 1; min-width: 0; height: 32px; padding: 0 10px; background: transparent; border-radius: var(--r-xs); text-align: left; font: var(--t-body); font-weight: 400; color: var(--on-surface); }
  .pick > :global(svg) { width: 16px; height: 16px; flex: none; }
  .pick:hover, .pick:focus-visible, .mark:hover, .mark:focus-visible { background: var(--row-on); box-shadow: none; }
  .t { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .default { flex: none; font: var(--t-meta); color: var(--outline); }
  .mark { display: flex; align-items: center; justify-content: center; width: 32px; height: 32px; flex: none; padding: 0; background: transparent; border-radius: var(--r-xs); color: var(--outline); }
  .mark > :global(svg) { width: 16px; height: 16px; opacity: 0; }
  .mark.on > :global(svg) { opacity: 1; color: var(--on-surface); }
  .mark:focus-visible > :global(svg) { opacity: 1; }
  .hint { margin: 4px 10px 2px; font: var(--t-meta); color: var(--outline); }
</style>
