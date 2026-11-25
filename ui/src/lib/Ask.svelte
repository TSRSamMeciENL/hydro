<script lang="ts">
  import { onMount } from "svelte";
  import { answer, keyAnswer, onAsk, type Asked } from "./ask";

  /** Shows each `ask()` question as a Material basic dialog; Escape or the scrim cancel, Enter confirms. */
  let question = $state<Asked | null>(null);
  let box = $state<HTMLDivElement>();
  let before: HTMLElement | null = null;

  // Capture runs before the sheets' and the console's own key handlers, so Escape closes only this dialog.
  function onKey(e: KeyboardEvent) {
    const ok = question ? keyAnswer(e.key) : null;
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
  <button class="scrim" aria-label="Cancel" onclick={() => answer(false)}></button>
  <div class="ask" role="alertdialog" aria-modal="true" aria-labelledby="ask-title" aria-describedby="ask-message" tabindex="-1" bind:this={box}>
    <h2 id="ask-title">{question.title}</h2>
    {#if question.message}<p id="ask-message">{question.message}</p>{/if}
    <div class="actions">
      <button class="btn text" onclick={() => answer(false)}>Cancel</button>
      <button class="btn filled" class:danger={question.danger} onclick={() => answer(true)}>{question.confirm}</button>
    </div>
  </div>
{/if}

<style>
  .scrim { position: fixed; inset: 0; z-index: 40; padding: 0; border-radius: 0; background: rgba(0, 0, 0, 0.5); }
  .scrim:hover, .scrim:active { box-shadow: none; }
  /* A compact basic dialog: a hairline box, a 16 px title, the actions at its right. */
  .ask { position: fixed; left: 50%; top: 50%; translate: -50% -50%; z-index: 41; width: min(400px, calc(100vw - 48px)); max-height: calc(100dvh - 48px); overflow: auto; padding: 16px 16px 12px 20px; border: var(--hair); border-radius: var(--r-sm); background: var(--surface-high); box-shadow: 0 8px 24px rgba(0, 0, 0, 0.5); outline: none; }
  h2 { margin: 0 0 8px; font-size: 16px; line-height: 22px; font-weight: 600; overflow-wrap: anywhere; }
  p { margin: 0; font-size: 13px; line-height: 19px; color: var(--on-surface-variant); overflow-wrap: anywhere; }
  .actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 16px; }
  .btn.danger { background: var(--error); color: var(--on-error); }
</style>
