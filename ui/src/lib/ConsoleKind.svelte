<script lang="ts">
  import Icon from "./Icon.svelte";
  import { isTopLayer } from "./Sheet.svelte";

  /** Windows or WSL for a new console in a Windows space; mounted once by consoleKind.ts, which calls `open`. */
  type Kind = "windows" | "wsl" | null;
  let shown = $state<{ name: string; cwd: string; distro: string; resolve: (kind: Kind) => void } | null>(null);
  let box = $state<HTMLDivElement>();
  let before: HTMLElement | null = null;

  /** Shows the choice; Escape, the scrim, the × or Cancel answer null. A newer question cancels the one still open. */
  export function open(name: string, cwd: string, distro: string): Promise<Kind> {
    shown?.resolve(null);
    if (!shown) before = document.activeElement as HTMLElement | null;
    return new Promise((resolve) => {
      shown = { name, cwd, distro, resolve };
      queueMicrotask(() => box?.focus({ preventScroll: true }));
    });
  }

  function pick(kind: Kind) {
    const s = shown;
    if (!s) return;
    shown = null;
    before?.focus?.({ preventScroll: true });
    s.resolve(kind);
  }

  // Capture runs before the sheets' and the console's own key handlers; only the top layer answers Escape.
  function onKey(e: KeyboardEvent) {
    if (!shown || e.key !== "Escape" || !isTopLayer(box)) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    pick(null);
  }
</script>

<svelte:window onkeydowncapture={onKey} />
{#if shown}
  <button class="scrim" aria-label="Cancelar" onclick={() => pick(null)}></button>
  <div class="kind" role="dialog" aria-modal="true" aria-labelledby="kind-title" tabindex="-1" data-layer bind:this={box}>
    <div class="head">
      <h2 id="kind-title">Abrir una consola en {shown.name}</h2>
      <button class="icon-btn sm" aria-label="Cancelar" title="Cancelar · Esc" onclick={() => pick(null)}><Icon name="i-close" size={18} /></button>
    </div>
    <div class="body">
      <button class="opt" onclick={() => pick("windows")}>
        <Icon name="i-terminal" />
        <span class="tx"><b>Consola de Windows</b><span title={shown.cwd}>PowerShell en {shown.cwd}</span></span>
      </button>
      <button class="opt" onclick={() => pick("wsl")}>
        <Icon name="i-terminal" />
        <span class="tx"><b>Consola WSL <span class="badge">WSL</span></b><span>{shown.distro}, en la carpeta de este proyecto</span></span>
      </button>
    </div>
    <div class="actions"><button class="btn text" onclick={() => pick(null)}>Cancelar</button></div>
  </div>
{/if}

<style>
  .scrim { position: fixed; inset: 0; z-index: 40; padding: 0; border-radius: 0; background: var(--scrim); }
  .scrim:hover, .scrim:active { box-shadow: none; }
  /* The dialog recipe (design/hydro-sidebar 03): --surface-container, --r-md, --shadow-dialog, 48 px header, × right. */
  .kind { position: fixed; left: 50%; top: 50%; translate: -50% -50%; z-index: 41; display: flex; flex-direction: column; width: min(460px, calc(100vw - 48px)); max-height: calc(100dvh - 48px); overflow: auto; border: var(--hair); border-radius: var(--r-md); background: var(--surface-container); box-shadow: var(--shadow-dialog); outline: none; }
  .head { flex: none; display: flex; align-items: center; gap: 10px; height: 48px; padding: 0 8px 0 20px; border-bottom: var(--hair); }
  h2 { flex: 1; min-width: 0; margin: 0; font: var(--t-title); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .body { padding: 6px 0; }
  .opt { width: 100%; display: flex; align-items: center; gap: 14px; min-height: 64px; padding: 12px 20px; border-radius: 0; background: transparent; text-align: left; }
  .opt:hover { background: var(--hover); box-shadow: none; }
  .tx { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .tx b { font: var(--t-body); font-weight: 500; }
  .tx > span { font: var(--t-meta); color: var(--on-surface-variant); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .badge { margin-left: 6px; padding: 0 5px; border-radius: var(--r-sm); background: var(--surface-highest); color: var(--on-surface-variant); font: 600 10px/16px var(--mono); letter-spacing: 0.04em; vertical-align: 1px; }
  .actions { display: flex; justify-content: flex-end; gap: 8px; padding: 12px 20px 16px; }
</style>
