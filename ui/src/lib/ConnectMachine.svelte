<script lang="ts">
  // "Conectar a otro equipo" (hydro-floating S7, artboard 13 screen 2): a desktop links another Hydro with the same
  // pairing code a phone uses, over the tailnet, and keeps that machine's own key like the phone does. Tailscale tells
  // hydrod whether this PC is reachable, not which Hydro machines exist on the tailnet, so the address is typed: an
  // empty peer list would suggest a discovery this app does not have.
  import { errorMessage } from "./api";
  import { normalizeCode, normalizeUrl, pairWith, parsePairing, pcLabel } from "./pairing";
  import type { PairedEntry } from "./machines";
  import { isTopLayer } from "./Sheet.svelte";
  import Icon from "./Icon.svelte";

  let { onlinked, oncancel }: { onlinked: (entry: PairedEntry) => void; oncancel: () => void } = $props();

  // svelte-ignore state_referenced_locally
  const label = pcLabel(navigator.userAgent);
  let address = $state("");
  let code = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);
  let box = $state<HTMLDivElement>();

  async function connect(ev?: SubmitEvent) {
    ev?.preventDefault();
    error = null;
    // The whole QR text pasted in the code field works too, as it does on the phone.
    const pasted = code.trim().toLowerCase().startsWith("hydro://") ? parsePairing(code) : null;
    const url = pasted ? pasted.url : normalizeUrl(address);
    const pairing = pasted ? pasted.code : normalizeCode(code);
    if (!url) return void (error = "Escribe la dirección del otro equipo, por ejemplo estudio-pc.tail1234.ts.net.");
    if (!pairing) return void (error = "Escribe el código que muestra el otro equipo: HYD-XXXX-XXXX.");
    busy = true;
    try {
      onlinked(await pairWith(fetch, url, pairing, label.name, label.platform));
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  // Only the top layer answers Escape (S5).
  function onKey(e: KeyboardEvent) {
    if (e.key !== "Escape" || !isTopLayer(box)) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    oncancel();
  }
</script>

<svelte:window onkeydowncapture={onKey} />

<button class="scrim" aria-label="Cerrar" onclick={oncancel}></button>
<div class="dialog" role="dialog" aria-modal="true" aria-labelledby="connect-title" data-layer bind:this={box}>
  <div class="dhead">
    <Icon name="i-monitor" size={18} />
    <h3 id="connect-title">Conectar a otro equipo</h3>
    <button class="icon-btn sm" aria-label="Cerrar" title="Cerrar · Esc" onclick={oncancel}><Icon name="i-close" size={16} /></button>
  </div>
  <form class="dbody" onsubmit={connect}>
    <p class="lead">En el otro PC abre Hydro, pulsa el nombre del equipo arriba a la izquierda → <b>Vincular un teléfono o PC</b> y elige <b>PC</b>: te da la dirección y el código.</p>
    <label class="field">O escribe la dirección
      <input bind:value={address} placeholder="estudio-pc.tail1234.ts.net o 100.101.4.2" autocomplete="off" spellcheck="false" inputmode="url" />
    </label>
    <label class="field">Código de vinculación
      <input class="mono" bind:value={code} placeholder="HYD-XXXX-XXXX" autocomplete="off" spellcheck="false" autocapitalize="characters" />
    </label>
    {#if error}<div class="err" role="alert">{error}</div>{/if}
    <div class="dactions">
      <button class="btn text" type="button" onclick={oncancel}>Cancelar</button>
      <button class="btn filled" type="submit" disabled={busy}>{busy ? "Conectando…" : "Conectar"}</button>
    </div>
  </form>
</div>

<style>
  /* The dialog recipe (design/hydro-sidebar 03): --surface-container, --r-md, --shadow-dialog, a 48 px header. */
  .scrim { position: fixed; inset: 0; z-index: 40; padding: 0; border-radius: 0; background: var(--scrim); }
  .scrim:hover, .scrim:active { box-shadow: none; }
  .dialog { position: fixed; left: 50%; top: 50%; transform: translate(-50%, -50%); z-index: 41; width: min(460px, calc(100vw - 32px)); max-height: calc(100dvh - 32px); overflow: auto; border: 1px solid var(--panel-line); border-radius: var(--r-md); background: var(--surface-container); box-shadow: var(--shadow-dialog); display: flex; flex-direction: column; }
  .dhead { flex: none; display: flex; align-items: center; gap: 10px; height: 48px; padding: 0 8px 0 20px; border-bottom: var(--hair); }
  .dhead h3 { flex: 1; min-width: 0; margin: 0; font: var(--t-title); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .dhead > :global(svg) { color: var(--on-surface-variant); }
  .dbody { display: flex; flex-direction: column; gap: 14px; padding: 18px 20px 20px; }
  .lead { margin: 0; font: var(--t-body); color: var(--on-surface-variant); }
  .field { display: flex; flex-direction: column; gap: 6px; font: var(--t-meta); color: var(--on-surface-variant); }
  .field input { height: 40px; font-size: 14px; }
  .field .mono { font: 15px var(--mono); letter-spacing: 0.08em; text-transform: uppercase; }
  .err { padding: 8px 12px; border-radius: var(--r-sm); background: var(--closed-bg); color: var(--error); font: var(--t-body); }
  .dactions { display: flex; justify-content: flex-end; gap: 8px; }
</style>
