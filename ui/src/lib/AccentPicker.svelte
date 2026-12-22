<script lang="ts">
  // The accent picker (odd/tasks/accent-color.md S1-S4, S7): the screenshot's swatches plus a "+" that opens the native
  // color picker, for both roles — "Color de acento" drives the primary tokens and "Trabajando", "Color secundario"
  // drives "Te necesita". Kept on this device (S5) by accent.ts; only Settings imports it, so it rides that lazy chunk
  // and costs the first screen nothing.
  import { ACCENTS, accentName, applyAccent, loadAccent, saveAccent, type AccentRole } from "./accent";

  let { role }: { role: AccentRole } = $props();

  /** This device's color for the role: the swatch row, the "+" field and the name all read it. */
  // svelte-ignore state_referenced_locally
  let color = $state(loadAccent(localStorage, role));
  let title = $derived(role === "primary" ? "Color de acento" : "Color secundario");
  let subtitle = $derived(role === "primary" ? "Botones, enlaces y «Trabajando»" : "«Te necesita»");

  /** Picking a swatch or a free color: kept on this device, applied now, and open terminals repaint their cursor (S6). */
  function choose(next: string) {
    color = next;
    saveAccent(localStorage, color, role);
    applyAccent(document.documentElement.style, color, role);
    window.dispatchEvent(new Event("hydro:accent"));
  }
</script>

<div class="accent">
  <div class="head">
    <span class="text"><b>{title}</b><span>{subtitle}</span></span>
    <span class="name label-m">{accentName(color)}</span>
  </div>
  <div class="row" role="group" aria-label={title}>
    {#each ACCENTS as a (a.hex)}
      <button
        class="sw"
        class:on={color === a.hex}
        style:background={a.hex}
        aria-label={a.name}
        aria-pressed={color === a.hex}
        title={a.name}
        onclick={() => choose(a.hex)}
      ></button>
    {/each}
    <label class="sw plus" class:on={!ACCENTS.some((a) => a.hex === color)} title="Otro color">
      <input type="color" value={color} aria-label="Otro color" oninput={(e) => choose((e.currentTarget as HTMLInputElement).value)} />
    </label>
  </div>
</div>

<style>
  /* Tokens only, except the "+" ring's decorative rainbow: a color wheel has no token. Desktop rows are 28 px swatches
     (40 px touch targets on phones); the selected one carries a ring over the surface. */
  .accent { display: flex; flex-direction: column; gap: 10px; padding: 10px 4px; border-bottom: var(--hair); flex: none; }
  .head { display: flex; align-items: baseline; gap: 12px; }
  .head .text { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .head .text b { font-weight: 500; }
  .head .text span { font: 12px/16px var(--font); color: var(--outline); }
  .name { flex: none; color: var(--on-surface-variant); }
  .row { display: flex; align-items: center; flex-wrap: wrap; gap: 10px; }
  .sw { width: 28px; height: 28px; padding: 0; border-radius: 50%; border: 0; position: relative; flex: none; }
  .sw:hover:not(:disabled) { box-shadow: none; }
  .sw.on, .sw.on:hover:not(:disabled) { box-shadow: 0 0 0 2px var(--surface), 0 0 0 4px var(--primary); }
  .sw.plus { display: grid; place-items: center; background: conic-gradient(#ff8f84, #f0d264, #86d993, #7fd4ec, #9ecaff, #c9b6ff, #ff9ec4, #ff8f84); cursor: pointer; }
  .sw.plus::after { content: "+"; width: 18px; height: 18px; border-radius: 50%; background: var(--surface); color: var(--on-surface); display: grid; place-items: center; font: 600 13px/1 var(--font); }
  .sw.plus input { position: absolute; width: 1px; height: 1px; padding: 0; border: 0; opacity: 0; clip-path: inset(50%); overflow: hidden; }
  /* Phone page (artboard 08 screen 7): the picker sits in the grouped card, with 40 px touch swatches. */
  :global(.settings.phone) .accent { padding: 12px 14px; border-bottom: 1px solid var(--surface-container); }
  :global(.settings.phone) .accent:last-child { border-bottom: 0; }
  :global(.settings.phone) .head .text b { font-size: 14px; line-height: 19px; }
  @media (max-width: 760px), (pointer: coarse) {
    .sw { width: 40px; height: 40px; }
    .sw.plus::after { width: 26px; height: 26px; font-size: 16px; }
  }
</style>
