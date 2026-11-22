<script lang="ts">
  import { onMount, type Snippet } from "svelte";
  import Icon from "./Icon.svelte";
  /**
   * A Material bottom sheet over a scrim (artboards 03, 07); Escape, the scrim or `onclose` dismiss it. A `dialog`
   * holds a whole view (its content scrolls inside): a tall bottom sheet on phones, a centered dialog with a close
   * button on wider screens; `large` makes that dialog fill most of the window (Settings).
   */
  let {
    title,
    onclose,
    dialog = false,
    large = false,
    children,
  }: { title: string; onclose: () => void; dialog?: boolean; large?: boolean; children: Snippet } = $props();
  let box: HTMLDivElement;
  onMount(() => box.focus({ preventScroll: true }));
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onclose()} />
<button class="scrim" aria-label="Close {title}" onclick={onclose}></button>
<div class="sheet" class:dialog class:large role="dialog" aria-modal="true" aria-label={title} tabindex="-1" bind:this={box}>
  <div class="grip"></div>
  <div class="title">
    <span>{title}</span>
    {#if dialog}<button class="icon-btn sm x" aria-label="Close" title="Close" onclick={onclose}><Icon name="i-close" size={18} /></button>{/if}
  </div>
  {#if dialog}
    <div class="body">{@render children()}</div>
  {:else}
    {@render children()}
  {/if}
</div>

<style>
  .scrim { position: fixed; inset: 0; z-index: 30; padding: 0; border-radius: 0; background: rgba(0, 0, 0, 0.45); }
  .scrim:hover, .scrim:active { box-shadow: none; }
  .sheet { position: fixed; left: 0; right: 0; bottom: 0; z-index: 31; max-height: 80dvh; overflow: auto; background: var(--surface-low); border-radius: 28px 28px 0 0; padding: 8px 0 calc(16px + env(safe-area-inset-bottom)); outline: none; }
  .grip { width: 32px; height: 4px; border-radius: 2px; background: var(--outline); margin: 6px auto 12px; }
  .title { display: flex; align-items: center; gap: 8px; padding: 0 20px 6px; font-size: 16px; font-weight: 600; }
  .title span { flex: 1; min-width: 0; }
  .x { display: none; }
  .sheet.dialog { height: 85dvh; max-height: none; display: flex; flex-direction: column; overflow: hidden; padding-bottom: 0; }
  .body { flex: 1; min-height: 0; container-type: inline-size; }
  .large .body { overflow: auto; }
  @media (min-width: 761px) {
    .sheet.dialog { left: 50%; right: auto; bottom: auto; top: 50%; translate: -50% -50%; width: min(640px, calc(100vw - 48px)); height: min(640px, calc(100dvh - 96px)); border-radius: var(--r-xl); padding-top: 20px; box-shadow: 0 8px 24px rgba(0, 0, 0, 0.5); }
    .sheet.dialog.large { width: min(960px, 92vw); height: min(720px, 88dvh); }
    .dialog .grip { display: none; }
    .dialog .title { padding: 0 16px 8px 24px; font-size: 22px; line-height: 28px; font-weight: 500; }
    .dialog .x { display: inline-grid; }
  }
</style>
