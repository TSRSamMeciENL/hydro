<script lang="ts">
  import Icon from "./Icon.svelte";
  import type { Toast } from "./events";

  let { toasts, phone, onopen, ondismiss }: { toasts: Toast[]; phone: boolean; onopen: (t: Toast) => void; ondismiss: (id: number) => void } = $props();
</script>

<!-- Agent notifications in a browser while the page is visible; the desktop app shows only native ones (showsToast). -->
<div class="toasts" class:phone aria-live="polite">
  {#each toasts as t (t.id)}
    <div class="toast" role="status">
      <span class="tx"><b>{t.title}</b><span>{t.body}</span></span>
      <button class="btn text sm" onclick={() => onopen(t)}>Abrir</button>
      <button class="icon-btn sm" title="Descartar" aria-label="Descartar" onclick={() => ondismiss(t.id)}><Icon name="i-close" size={16} /></button>
    </div>
  {/each}
</div>

<style>
  .toasts { position: fixed; z-index: 50; left: 50%; bottom: 24px; transform: translateX(-50%); width: min(560px, calc(100vw - 32px)); display: flex; flex-direction: column; gap: 8px; }
  .toasts.phone { bottom: 96px; }
  /* The floating-notice recipe (design/hydro-sidebar 03): --surface-highest, --r-sm, --shadow-pop, actions right, × last. */
  .toast { display: flex; align-items: center; gap: 8px; padding: 10px 8px 10px 16px; border: 1px solid var(--panel-line); border-radius: var(--r-sm); background: var(--surface-highest); color: var(--on-surface); box-shadow: var(--shadow-pop); }
  .tx { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .tx b { font: var(--t-body); font-weight: 600; }
  .tx span { font: var(--t-meta); color: var(--on-surface-variant); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
