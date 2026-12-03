<script lang="ts">
  import { onMount } from "svelte";
  import Icon from "./Icon.svelte";
  import { isTopLayer } from "./Sheet.svelte";
  import { answer, keyAnswer, onAsk, type Asked } from "./ask";

  /**
   * Shows each `ask()` question as the standard dialog of design/hydro-sidebar 03: --surface-container, --r-md, a 48 px
   * title row with a close button, the actions at the right. Escape (capture, only on top) or the scrim cancel, Enter
   * confirms.
   */
  let question = $state<Asked | null>(null);
  let box = $state<HTMLDivElement>();
  let before: HTMLElement | null = null;

  // Capture runs before the sheets' and the console's own key handlers, so Escape closes only the top layer.
  function onKey(e: KeyboardEvent) {
    if (!question || !isTopLayer(box)) return;
    const ok = keyAnswer(e.key);
    if (ok === null) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    answer(ok);
  }

  onMount(() =>
    onAsk((q) => {
      if (q && !question) before = document.activeElement as HTMLElement | null;
      question = q;
      if (q) queueMicrotask(() => box?.focus({ preventScroll: true }));
      else before?.focus?.({ preventScroll: true });
    }),
  );
</script>

<svelte:window onkeydowncapture={onKey} />
{#if question}
  <button class="scrim" aria-label="Cancelar" onclick={() => answer(false)}></button>
  <div class="ask" role="alertdialog" aria-modal="true" aria-labelledby="ask-title" aria-describedby="ask-message" tabindex="-1" data-layer bind:this={box}>
    <div class="head">
      <h2 id="ask-title">{question.title}</h2>
      <button class="icon-btn sm" aria-label="Cancelar" title="Cancelar · Esc" onclick={() => answer(false)}><Icon name="i-close" size={18} /></button>
    </div>
    {#if question.message}<p id="ask-message">{question.message}</p>{/if}
    <div class="actions">
      <button class="btn text" onclick={() => answer(false)}>Cancelar</button>
      <button class="btn filled" class:danger={question.danger} onclick={() => answer(true)}>{question.confirm}</button>
    </div>
  </div>
{/if}

<style>
  .scrim { position: fixed; inset: 0; z-index: 40; padding: 0; border-radius: 0; background: var(--scrim); }
  .scrim:hover, .scrim:active { box-shadow: none; }
  /* The dialog recipe: --surface-container, --r-md, --shadow-dialog, a 48 px header with the title and the ×. */
  .ask { position: fixed; left: 50%; top: 50%; translate: -50% -50%; z-index: 41; display: flex; flex-direction: column; width: min(440px, calc(100vw - 48px)); max-height: calc(100dvh - 48px); border: 1px solid var(--panel-line); border-radius: var(--r-md); background: var(--surface-container); box-shadow: var(--shadow-dialog); outline: none; }
  .head { flex: none; display: flex; align-items: center; gap: 10px; height: 48px; padding: 0 8px 0 20px; border-bottom: var(--hair); }
  h2 { flex: 1; min-width: 0; margin: 0; font: var(--t-title); overflow-wrap: anywhere; }
  p { margin: 0; padding: 16px 20px 0; font: var(--t-body); color: var(--on-surface-variant); overflow-wrap: anywhere; }
  .actions { display: flex; justify-content: flex-end; gap: 8px; padding: 12px 20px 16px; }
  .btn.danger { background: var(--error); color: var(--on-error); }
</style>
