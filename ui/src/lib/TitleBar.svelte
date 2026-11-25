<script lang="ts">
  import { onMount, type Snippet } from "svelte";
  import { tauriInvoke } from "./events";
  import { maximizeLook, windowControls } from "./titlebar";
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
    <span class="logo"><svg width="16" height="16" viewBox="0 0 24 24" aria-hidden="true"><path d="M4.5 10.5V9A4.5 4.5 0 0 1 13.5 9V10.5H4.5ZM4.5 9H13.5A1.5 1.5 0 0 1 15 10.5V10.5A1.5 1.5 0 0 1 13.5 12H4.5A1.5 1.5 0 0 1 3 10.5V10.5A1.5 1.5 0 0 1 4.5 9ZM6.75 10.5H11.25A.75.75 0 0 1 12 11.25V18.75A.75.75 0 0 1 11.25 19.5H6.75A.75.75 0 0 1 6 18.75V11.25A.75.75 0 0 1 6.75 10.5ZM2.25 13.5H5.25A.75.75 0 0 1 6 14.25V15.75A.75.75 0 0 1 5.25 16.5H2.25A.75.75 0 0 1 1.5 15.75V14.25A.75.75 0 0 1 2.25 13.5ZM12.75 13.5H14.25A.75.75 0 0 1 15 14.25V15.75A.75.75 0 0 1 14.25 16.5H12.75A.75.75 0 0 1 12 15.75V14.25A.75.75 0 0 1 12.75 13.5ZM4.5 19.5H13.5A1.5 1.5 0 0 1 15 21V21A1.5 1.5 0 0 1 13.5 22.5H4.5A1.5 1.5 0 0 1 3 21V21A1.5 1.5 0 0 1 4.5 19.5ZM18 13.5H21A1.5 1.5 0 0 1 22.5 15V15A1.5 1.5 0 0 1 21 16.5H18A1.5 1.5 0 0 1 16.5 15V15A1.5 1.5 0 0 1 18 13.5ZM18 19.5H18A1.5 1.5 0 0 1 19.5 21V21A1.5 1.5 0 0 1 18 22.5H18A1.5 1.5 0 0 1 16.5 21V21A1.5 1.5 0 0 1 18 19.5Z" fill="currentColor" /></svg></span>Hydro<span class="dot {error ? 'error' : 'done'}"></span>
  </span>
  <div class="mid">{@render children?.()}</div>
  <div class="ctl">
    <button title="Minimize" aria-label="Minimize" onclick={win.minimize}><svg viewBox="0 0 16 16"><path d="M3.5 8.5h9" /></svg></button>
    <button title={look.label} aria-label={look.label} onclick={() => win.toggleMaximize().then((m) => (maximized = m))}><svg viewBox="0 0 16 16"><path d={look.path} /></svg></button>
    <button class="close" title="Close (Hydro keeps running in the tray)" aria-label="Close" onclick={win.close}><svg viewBox="0 0 16 16"><path d="M4 4l8 8M12 4l-8 8" /></svg></button>
  </div>
</header>

<style>
  /* One 32 px strip (--bar = --strip): brand, the console and file tabs, the window buttons (artboard 06). */
  .titlebar { position: fixed; top: 0; left: 0; right: 0; z-index: 40; display: flex; align-items: stretch; height: var(--bar); background: var(--surface-low); border-bottom: var(--hair); user-select: none; }
  .brand { display: flex; align-items: center; gap: 8px; padding: 0 10px; font-size: 13px; font-weight: 600; flex: none; }
  .logo { width: 20px; height: 20px; border-radius: 5px; background: linear-gradient(135deg, var(--primary-container), var(--on-primary)); color: var(--on-primary-container); display: grid; place-items: center; }
  .logo svg { width: 14px; height: 14px; }
  .dot { width: 6px; height: 6px; }
  .mid { flex: 1; min-width: 0; display: flex; }
  .ctl { display: flex; flex: none; }
  .ctl button { width: 46px; height: 100%; padding: 0; border-radius: 0; background: transparent; color: var(--on-surface-variant); display: grid; place-items: center; }
  .ctl button:hover { box-shadow: none; background: var(--hover); color: var(--on-surface); }
  .ctl .close:hover { background: #c42b1c; color: #fff; }
  svg { width: 16px; height: 16px; fill: none; stroke: currentColor; stroke-width: 1; }
</style>
