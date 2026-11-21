<script lang="ts">
  import { onMount, type Snippet } from "svelte";
  /** A Material bottom sheet over a scrim (artboards 03, 07); Escape, the scrim or `onclose` dismiss it. */
  let { title, onclose, children }: { title: string; onclose: () => void; children: Snippet } = $props();
  let box: HTMLDivElement;
  onMount(() => box.focus({ preventScroll: true }));
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onclose()} />
<button class="scrim" aria-label="Close {title}" onclick={onclose}></button>
<div class="sheet" role="dialog" aria-modal="true" aria-label={title} tabindex="-1" bind:this={box}>
  <div class="grip"></div>
  <div class="title">{title}</div>
  {@render children()}
</div>

<style>
  .scrim { position: fixed; inset: 0; z-index: 30; padding: 0; border-radius: 0; background: rgba(0, 0, 0, 0.45); }
  .scrim:hover, .scrim:active { box-shadow: none; }
  .sheet { position: fixed; left: 0; right: 0; bottom: 0; z-index: 31; max-height: 80dvh; overflow: auto; background: var(--surface-low); border-radius: 28px 28px 0 0; padding: 8px 0 calc(16px + env(safe-area-inset-bottom)); outline: none; }
  .grip { width: 32px; height: 4px; border-radius: 2px; background: var(--outline); margin: 6px auto 12px; }
  .title { padding: 0 20px 6px; font-size: 16px; font-weight: 600; }
</style>
