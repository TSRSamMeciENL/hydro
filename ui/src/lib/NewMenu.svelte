<script lang="ts">
  // The tab strip's "+" question (S6, artboard design/hydro-floating/10): exactly two answers — a console or an agent —
  // and nothing about what each one runs. Mounted once by consoleKind.ts, in the dialog's lazy chunk.
  import Icon from "./Icon.svelte";
  import { isTopLayer } from "./Sheet.svelte";
  import type { PlusPick } from "./consoleCommands";

  let shown = $state<{ x: number; y: number; resolve: (p: PlusPick) => void } | null>(null);
  let box = $state<HTMLDivElement>();
  let before: HTMLElement | null = null;

  /** Shows the two answers under `anchor`; Escape, a click outside or a second question answer null. */
  export function open(anchor: HTMLElement): Promise<PlusPick> {
    shown?.resolve(null);
    if (!shown) before = document.activeElement as HTMLElement | null;
    const at = anchor.getBoundingClientRect();
    return new Promise((resolve) => {
      shown = {
        x: Math.max(4, Math.min(at.left, innerWidth - 158)),
        y: Math.max(4, Math.min(at.bottom + 4, innerHeight - 80)),
        resolve,
      };
      queueMicrotask(() => box?.focus({ preventScroll: true }));
    });
  }

  /** An answer: it closes, hands the focus back to the "+" and says which kind to open. */
  function pick(kind: PlusPick) {
    const s = shown;
    if (!s) return;
    shown = null;
    before?.focus?.({ preventScroll: true });
    s.resolve(kind);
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

  /** Down and Up walk the two answers, like any menu. */
  function arrows(e: KeyboardEvent) {
    if (!shown || (e.key !== "ArrowDown" && e.key !== "ArrowUp")) return;
    const items = [...(box?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? [])];
    if (!items.length) return;
    e.preventDefault();
    const at = items.indexOf(document.activeElement as HTMLElement);
    const next = e.key === "ArrowDown" ? (at + 1) % items.length : at <= 0 ? items.length - 1 : at - 1;
    items[next].focus();
  }
</script>

<svelte:window onkeydowncapture={onKey} />
{#if shown}
  <button class="scrim" aria-label="Cerrar el menú" onclick={close}></button>
  <div class="menu" role="menu" aria-label="Nueva consola o agente" tabindex="-1" data-layer bind:this={box} onkeydown={arrows} style:left="{shown.x}px" style:top="{shown.y}px">
    <button role="menuitem" tabindex="-1" onclick={() => pick("console")}><Icon name="i-terminal" size={16} />Consola</button>
    <button role="menuitem" tabindex="-1" onclick={() => pick("agent")}><Icon name="i-bot" size={16} />Agente</button>
  </div>
{/if}

<style>
  .scrim { position: fixed; inset: 0; z-index: 44; padding: 0; border-radius: 0; background: transparent; }
  .scrim:hover, .scrim:active { box-shadow: none; }
  /* The mockup's menu (artboard 01's dialog and row recipes): the dialog's own surface, a --panel-line edge, --r-md and
     --shadow-dialog, 5 px of padding and 32 px rows on --r-sm; the hover is the 8 % --hover layer. */
  .menu { position: fixed; z-index: 45; width: 156px; padding: 5px; background: var(--surface-container); border: 1px solid var(--panel-line); border-radius: var(--r-md); box-shadow: var(--shadow-dialog); outline: none; }
  .menu [role="menuitem"] { display: flex; align-items: center; gap: 10px; width: 100%; height: 32px; padding: 0 10px; background: transparent; border-radius: var(--r-sm); text-align: left; font-size: 13px; font-weight: 400; color: var(--on-surface); }
  .menu [role="menuitem"] > :global(svg) { width: 15px; height: 15px; flex: none; color: var(--on-surface-variant); }
  .menu [role="menuitem"]:hover, .menu [role="menuitem"]:focus-visible { background: var(--hover); box-shadow: none; }
</style>
