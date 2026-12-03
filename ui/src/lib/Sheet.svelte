<script module lang="ts">
  // One escape rule for every overlay layer (design/hydro-sidebar 03): each layer marks its own element with
  // `data-layer`, and only the last one in the document (the one on top) answers Escape, in the capture phase.
  // Ask.svelte uses the same convention, so an Ask over a sheet closes only the Ask.
  export const isTopLayer = (el?: HTMLElement) => [...document.querySelectorAll("[data-layer]")].pop() === el;
</script>

<script lang="ts">
  import { onMount, type Snippet } from "svelte";
  import Icon from "./Icon.svelte";
  /**
   * A Material overlay (design/hydro-sidebar 03): a bottom sheet on phones, a centered dialog when `dialog`; a scrim
   * closes it too. `large` makes the dialog fill most of the window (Settings). `icon` draws the dialog's own 18 px
   * glyph before the heading (artboard 07 `.dh`). Every sheet has a 48 px title row with the close button; Escape closes
   * only the top layer.
   */
  let {
    title,
    icon,
    onclose,
    dialog = false,
    large = false,
    children,
  }: { title: string; icon?: string; onclose: () => void; dialog?: boolean; large?: boolean; children: Snippet } = $props();
  let box = $state<HTMLDivElement>();
  onMount(() => box?.focus({ preventScroll: true }));

  // Capture runs before the console's and the views' own key handlers; the guard keeps a lower layer open.
  function onKey(e: KeyboardEvent) {
    if (e.key !== "Escape" || !isTopLayer(box)) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    onclose();
  }
</script>

<svelte:window onkeydowncapture={onKey} />
<button class="scrim" aria-label="Cerrar" title="Cerrar" onclick={onclose}></button>
<div class="sheet" class:dialog class:large role="dialog" aria-modal="true" aria-label={title} tabindex="-1" data-layer bind:this={box}>
  <div class="grip"></div>
  <div class="title">
    {#if icon}<Icon name={icon} size={18} />{/if}
    <span>{title}</span>
    <button class="icon-btn sm x" aria-label="Cerrar" title="Cerrar · Esc" onclick={onclose}><Icon name="i-close" size={18} /></button>
  </div>
  <div class="body">{@render children()}</div>
</div>

<style>
  .scrim { position: fixed; inset: 0; z-index: 30; padding: 0; border-radius: 0; background: var(--scrim); }
  .scrim:hover, .scrim:active { box-shadow: none; }
  /* Phones: a bottom sheet (--r-xl top, 48 px title row) on the dialog's own surface, elevation and scrim. */
  .sheet { position: fixed; left: 0; right: 0; bottom: 0; z-index: 31; max-height: 80dvh; overflow: auto; background: var(--surface-container); border: 1px solid var(--panel-line); border-radius: var(--r-xl) var(--r-xl) 0 0; box-shadow: var(--shadow-dialog); padding: 6px 0 calc(8px + env(safe-area-inset-bottom)); outline: none; }
  .grip { width: 32px; height: 4px; border-radius: 2px; background: var(--outline); margin: 4px auto 0; }
  /* The mockup's title row (artboard 01 `.dlg .dh`): 14/12 px above and below an 18 px inset, around a 15/22 heading. */
  .title { display: flex; align-items: center; gap: 10px; height: 48px; padding: 14px 12px 12px 18px; font: 600 15px/22px var(--font); }
  .title span { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .title :global(svg) { width: 18px; height: 18px; }
  .sheet.dialog { height: 85dvh; max-height: none; display: flex; flex-direction: column; overflow: hidden; padding-bottom: 0; }
  .body { min-height: 0; }
  .dialog .body { flex: 1; container-type: inline-size; }
  .large .body { overflow: auto; }
  /* Wider screens: a centered dialog on --r-md, its title row over a hairline. */
  @media (min-width: 761px) {
    .sheet.dialog { left: 50%; right: auto; bottom: auto; top: 50%; translate: -50% -50%; width: min(640px, calc(100vw - 48px)); height: min(640px, calc(100dvh - 96px)); border-radius: var(--r-md); padding-top: 0; }
    .sheet.dialog.large { width: min(960px, 92vw); height: min(720px, 88dvh); }
    .dialog .grip { display: none; }
    .dialog .title { flex: none; border-bottom: var(--hair); }
  }
</style>
