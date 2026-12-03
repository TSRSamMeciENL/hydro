<script lang="ts">
  import { onMount, type Snippet } from "svelte";
  import { tauriInvoke } from "./events";
  import { maximizeLook, windowControls } from "./titlebar";
  /**
   * The desktop app's title bar (its window is frameless): the console tabs, the search and the window buttons. It starts
   * at the left panel's right edge (`left`, sidebar-redesign S10): the panel's brand row is the bar's left end. Its empty
   * parts move the window (Tauri's `data-tauri-drag-region`, so Windows snap works) and a double click maximizes it;
   * Close hides the app to the tray, as the system button did.
   */
  let { left = 0, children }: { left?: number; children?: Snippet } = $props();
  const win = windowControls(tauriInvoke(window)!);
  let maximized = $state(false);
  let look = $derived(maximizeLook(maximized));
  // Maximizing from the bar, Win+↑ or snapping all resize the page.
  const sync = () => win.isMaximized().then((m) => (maximized = m), () => {});
  onMount(() => {
    sync();
    addEventListener("resize", sync);
    return () => removeEventListener("resize", sync);
  });
</script>

<header class="titlebar" style:--left="{left}px" data-tauri-drag-region="deep">
  <div class="mid">{@render children?.()}</div>
  <div class="ctl">
    <button title="Minimizar" aria-label="Minimizar" onclick={win.minimize}><svg viewBox="0 0 16 16"><path d="M3.5 8.5h9" /></svg></button>
    <button title={look.label} aria-label={look.label} onclick={() => win.toggleMaximize().then((m) => (maximized = m))}><svg viewBox="0 0 16 16"><path d={look.path} /></svg></button>
    <button class="close" title="Cerrar (Hydro sigue en la bandeja)" aria-label="Cerrar" onclick={win.close}><svg viewBox="0 0 16 16"><path d="M4 4l8 8M12 4l-8 8" /></svg></button>
  </div>
</header>

<style>
  /* One 40 px strip (--bar = --title-h, hydro-floating S14): the console and file tabs, then the window buttons. It
     begins where the left panel ends, whose brand row (Sidebar.svelte) covers the same row, and it fills the window
     maximized or restored (its left follows the panel's width on every resize). */
  .titlebar { position: fixed; top: 0; left: var(--left); right: 0; z-index: 40; display: flex; align-items: stretch; height: var(--bar); background: transparent; user-select: none; }
  .mid { flex: 1; min-width: 0; display: flex; }
  .ctl { display: flex; flex: none; }
  .ctl button { width: 46px; height: 100%; padding: 0; border-radius: 0; background: transparent; color: var(--on-surface-variant); display: grid; place-items: center; }
  .ctl button:hover { box-shadow: none; background: var(--hover); color: var(--on-surface); }
  .ctl .close:hover { background: #c42b1c; color: #fff; }
  svg { width: 16px; height: 16px; fill: none; stroke: currentColor; stroke-width: 1; }
</style>
