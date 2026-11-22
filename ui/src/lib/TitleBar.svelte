<script lang="ts">
  import { onMount, type Snippet } from "svelte";
  import { tauriInvoke } from "./events";
  import { maximizeLook, windowControls } from "./titlebar";
  import Icon from "./Icon.svelte";
  /**
   * The desktop app's title bar (its window is frameless): the brand, `children` (the console tabs) and the window
   * buttons. Its empty parts move the window (Tauri's `data-tauri-drag-region`, so Windows snap works) and a double
   * click maximizes it; Close hides the app to the tray, as the system button did.
   */
  let { error, children }: { error: string | null; children?: Snippet } = $props();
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

<header class="titlebar" data-tauri-drag-region="deep">
  <span class="brand" title={error ? `Error: ${error}` : "Connected"}>
    <span class="logo"><Icon name="i-terminal" size={16} /></span>Hydro<span class="dot {error ? 'error' : 'done'}"></span>
  </span>
  <div class="mid">{@render children?.()}</div>
  <div class="ctl">
    <button title="Minimize" aria-label="Minimize" onclick={win.minimize}><svg viewBox="0 0 16 16"><path d="M3.5 8.5h9" /></svg></button>
    <button title={look.label} aria-label={look.label} onclick={() => win.toggleMaximize().then((m) => (maximized = m))}><svg viewBox="0 0 16 16"><path d={look.path} /></svg></button>
    <button class="close" title="Close (Hydro keeps running in the tray)" aria-label="Close" onclick={win.close}><svg viewBox="0 0 16 16"><path d="M4 4l8 8M12 4l-8 8" /></svg></button>
  </div>
</header>

<style>
  .titlebar { position: fixed; top: 0; left: 0; right: 0; z-index: 40; display: flex; align-items: stretch; height: var(--bar); background: var(--surface-low); border-bottom: 1px solid var(--outline-variant); user-select: none; }
  .brand { display: flex; align-items: center; gap: 8px; padding: 0 12px 0 10px; font-size: 13px; font-weight: 600; flex: none; }
  .logo { width: 22px; height: 22px; border-radius: 6px; background: var(--primary-container); color: var(--on-primary-container); display: grid; place-items: center; }
  .dot { width: 6px; height: 6px; }
  .mid { flex: 1; min-width: 0; display: flex; }
  .ctl { display: flex; flex: none; }
  .ctl button { width: 46px; height: 100%; padding: 0; border-radius: 0; background: transparent; color: var(--on-surface-variant); display: grid; place-items: center; }
  .ctl button:hover { box-shadow: none; background: var(--hover); color: var(--on-surface); }
  .ctl .close:hover { background: #c42b1c; color: #fff; }
  svg { width: 16px; height: 16px; fill: none; stroke: currentColor; stroke-width: 1; }
</style>
