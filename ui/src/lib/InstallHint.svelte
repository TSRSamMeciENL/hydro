<script lang="ts">
  // The phone browser's install hint (odd/tasks/browser-phone.md T2, S2 C): an iPhone or iPad gets Safari's two taps,
  // Android the browser's own install prompt behind a button. Nothing shows inside either Tauri app, in an already
  // installed Hydro, or once the owner has said "Ahora no". It rides the phone's Machines screen, a lazy chunk.
  import { onMount } from "svelte";
  import Icon from "./Icon.svelte";
  import { tauriInvoke } from "./events";
  import {
    dismissHint,
    hintDismissed,
    hintNote,
    installHint,
    isStandalone,
    onInstallPrompt,
    pendingInstallPrompt,
    platformOf,
    takeInstallPrompt,
    type HintKind,
    type InstallPrompt,
  } from "./pwa";

  let hint = $state<HintKind | null>(null);
  let prompt = $state<InstallPrompt | null>(null);

  /** Android's "Instalar" needs Chrome's deferred prompt, which this card may outlive or precede: the decision is
   *  taken again whenever one arrives (the entry keeps the event even when it comes before this chunk loads). */
  function decide() {
    const kind = installHint({
      platform: platformOf(navigator.userAgent, navigator.maxTouchPoints),
      app: tauriInvoke(window) !== null,
      standalone: isStandalone(window),
      dismissed: hintDismissed(localStorage),
      prompt: pendingInstallPrompt(),
    });
    if (kind === "install") prompt = takeInstallPrompt();
    hint = kind;
  }

  onMount(() => {
    decide();
    return onInstallPrompt(decide);
  });

  function dismiss() {
    hint = null;
    dismissHint(localStorage);
  }

  /** Android's own install prompt, on the owner's tap; the hint is spent either way. */
  async function install() {
    const deferred = prompt;
    dismiss();
    await deferred?.prompt().catch(() => {});
  }
</script>

{#if hint}
  <div class="hint">
    <span class="mark"><Icon name="i-hydro" size={18} /></span>
    <span class="tx">
      <b>Instala Hydro</b>
      {#if hint === "ios"}
        <span>Toca <b>Compartir</b> y luego <b>Agregar a pantalla de inicio</b>.</span>
        <span class="soon">{hintNote("ios")}</span>
      {:else}
        <span>Se abre como una app, sin la barra del navegador.</span>
      {/if}
    </span>
    {#if hint === "install"}
      <button class="go" onclick={install}>Instalar</button>
    {/if}
    <button class="icon-btn" aria-label="Ahora no" title="Ahora no" onclick={dismiss}><Icon name="i-close" size={16} /></button>
  </div>
{/if}

<style>
  /* A floating card like the machine ones under it: the panel surface, a hairline edge, the card radius. */
  .hint { display: flex; align-items: center; gap: 10px; padding: 10px 8px 10px 12px; border-radius: var(--r-md); border: 1px solid var(--panel-line); background: var(--panel-bg); }
  .mark { width: 32px; height: 32px; flex: none; display: grid; place-items: center; border-radius: var(--r-sm); background: var(--primary-container); color: var(--on-primary-container); }
  .tx { flex: 1; min-width: 0; display: flex; flex-direction: column; font-size: 12.5px; line-height: 17px; color: var(--on-surface-variant); }
  .tx b { font-size: 13px; line-height: 18px; font-weight: 600; color: var(--on-surface); }
  .tx span b { font-weight: 600; color: var(--on-surface); }
  .tx .soon { color: var(--outline); }
  .go { flex: none; min-height: 32px; padding: 0 14px; border: 0; border-radius: var(--r-full); background: var(--primary); color: var(--on-primary); font: 600 12.5px/1 var(--font); }
</style>
